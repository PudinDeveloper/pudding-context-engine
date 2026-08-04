//! MCP server over stdio (JSON-RPC 2.0, newline-delimited).
//!
//! Deliberately few tools. A retrieval server that exposes ten knobs invites the
//! model to grep in a loop; the whole point is that one call returns assembled,
//! budget-bounded context.

use anyhow::Result;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::index::{index_repo, IndexOptions};
use crate::search::{pack, search, SearchOptions};
use crate::store::Store;

const PROTOCOL_VERSION: &str = "2024-11-05";

/// Above this many indexed files we skip the startup refresh. The no-op rescan
/// is 26 ms on a 1577-file repo and the walk is O(files), so a very large
/// monorepo could add seconds to session startup — which the user would
/// experience as their assistant being slow to wake up, and would never trace
/// back to here.
const AUTO_REFRESH_FILE_LIMIT: i64 = 20_000;

pub fn serve(root: PathBuf) -> Result<()> {
    // Announce this session. Never fatal: a server that cannot write its lock
    // must still serve — the status panel losing a row is a far smaller failure
    // than an assistant losing its retrieval.
    let _session = match crate::session::acquire(&root) {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("pudding: could not register session: {e}");
            None
        }
    };
    if let Err(e) = crate::registry::record(&root) {
        eprintln!("pudding: could not record repo in registry: {e}");
    }

    let mut store = Store::open(&root)?;
    refresh_on_startup(&root, &mut store);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                write(&mut stdout, error_response(Value::Null, -32700, &format!("parse error: {e}")))?;
                continue;
            }
        };

        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let id = req.get("id").cloned();

        // Notifications carry no id and get no reply.
        let Some(id) = id else { continue };

        let response = match method {
            "initialize" => ok(id, json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "pudding", "version": env!("CARGO_PKG_VERSION") }
            })),
            "ping" => ok(id, json!({})),
            "tools/list" => ok(id, json!({ "tools": tool_schemas() })),
            "tools/call" => match call_tool(&root, &mut store, &req) {
                Ok(text) => ok(id, json!({ "content": [{ "type": "text", "text": text }] })),
                Err(e) => ok(id, json!({
                    "content": [{ "type": "text", "text": format!("error: {e}") }],
                    "isError": true
                })),
            },
            other => error_response(id, -32601, &format!("unknown method: {other}")),
        };
        write(&mut stdout, response)?;
    }
    Ok(())
}

/// Bring the index up to date as the session opens.
///
/// This is what makes a daemon unnecessary for freshness: the only moment the
/// index has to be current is the moment an assistant starts asking, and that is
/// exactly now. Diagnostics go to **stderr** — stdout is the JSON-RPC channel and
/// a stray byte there corrupts the protocol.
fn refresh_on_startup(root: &Path, store: &mut Store) {
    let known_files = store.stats().map(|s| s.files).unwrap_or(0);
    if known_files > AUTO_REFRESH_FILE_LIMIT {
        eprintln!(
            "pudding: {known_files} indexed files exceeds the {AUTO_REFRESH_FILE_LIMIT} \
             auto-refresh limit; skipping startup refresh (run `pudding index`)"
        );
        return;
    }
    match index_repo(root, store, &IndexOptions { quiet: true, ..Default::default() }) {
        Ok(r) if r.indexed > 0 || r.removed > 0 => eprintln!(
            "pudding: refreshed {} file(s), removed {}, in {}ms",
            r.indexed, r.removed, r.elapsed_ms
        ),
        Ok(_) => {}
        Err(e) => eprintln!("pudding: startup refresh failed: {e}"),
    }
}

fn tool_schemas() -> Value {
    json!([
        {
            "name": "search_code",
            "description": "Search this repository and return assembled source context — \
                            the relevant spans, merged and budget-bounded, with each file's \
                            imports. Accepts a natural-language question or a bag of symbol \
                            and file names. Prefer one call over a grep/read loop.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Question or symbol/file names." },
                    "limit": { "type": "integer", "description": "Max spans to return (default 10)." },
                    "path_prefix": { "type": "string", "description": "Restrict to a subtree, e.g. 'src/api'." },
                    "token_budget": { "type": "integer", "description": "Approx token ceiling (default 6000)." }
                },
                "required": ["query"]
            }
        },
        {
            "name": "read_span",
            "description": "Read an exact line range of a file in this repository.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Repo-relative path." },
                    "start_line": { "type": "integer" },
                    "end_line": { "type": "integer" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "index_status",
            "description": "Report index freshness and coverage: file and chunk counts by language.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "reindex",
            "description": "Bring the index up to date with the working tree. Incremental.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn call_tool(root: &Path, store: &mut Store, req: &Value) -> Result<String> {
    let params = req.get("params").cloned().unwrap_or(json!({}));
    let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));

    match name {
        "search_code" => {
            let query = args
                .get("query")
                .and_then(|q| q.as_str())
                .ok_or_else(|| anyhow::anyhow!("`query` is required"))?;
            let opts = SearchOptions {
                limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize,
                token_budget: args
                    .get("token_budget")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(6_000) as usize,
                path_prefix: args
                    .get("path_prefix")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            };
            let hits = search(store, query, &opts)?;
            if hits.is_empty() {
                return Ok(format!("No matches for {query:?}. The index may be stale — try `reindex`."));
            }
            let body = pack(store, root, &hits, opts.token_budget)?;
            let summary = hits
                .iter()
                .map(|h| {
                    let sym = h.hit.symbol.as_deref().unwrap_or(&h.hit.kind);
                    format!("- {}:{}-{}  {sym}", h.hit.path, h.hit.start_line, h.hit.end_line)
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(format!("{} span(s) for {query:?}:\n{summary}\n\n{body}", hits.len()))
        }
        "read_span" => {
            let path = args
                .get("path")
                .and_then(|p| p.as_str())
                .ok_or_else(|| anyhow::anyhow!("`path` is required"))?;
            let abs = root.join(path);
            anyhow::ensure!(
                abs.starts_with(root),
                "path escapes the repository root"
            );
            let text = std::fs::read_to_string(&abs)?;
            let start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let end = args.get("end_line").and_then(|v| v.as_u64()).unwrap_or(u64::MAX) as usize;
            let body: Vec<String> = text
                .lines()
                .enumerate()
                .filter(|(i, _)| *i + 1 >= start && *i + 1 <= end)
                .map(|(i, l)| format!("{:>6}  {l}", i + 1))
                .collect();
            Ok(format!("{path}\n```\n{}\n```", body.join("\n")))
        }
        "index_status" => {
            let s = store.stats()?;
            let langs = s
                .langs
                .iter()
                .map(|(l, n)| format!("  {l}: {n}"))
                .collect::<Vec<_>>()
                .join("\n");
            let age = s
                .indexed_at
                .map(|t| format!("{}s ago", crate::store::now_secs().saturating_sub(t)))
                .unwrap_or_else(|| "never".into());
            Ok(format!(
                "root: {}\nfiles: {}\nchunks: {}\nsource bytes: {}\nlast indexed: {age}\n\nby language:\n{langs}",
                root.display(),
                s.files,
                s.chunks,
                s.bytes
            ))
        }
        "reindex" => {
            let r = index_repo(root, store, &IndexOptions { quiet: true, ..Default::default() })?;
            Ok(format!(
                "indexed {} file(s) ({} chunks), {} unchanged, {} removed, in {}ms",
                r.indexed, r.chunks, r.unchanged, r.removed, r.elapsed_ms
            ))
        }
        other => anyhow::bail!("unknown tool: {other}"),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_response(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn write(out: &mut std::io::Stdout, value: Value) -> Result<()> {
    writeln!(out, "{value}")?;
    out.flush()?;
    Ok(())
}
