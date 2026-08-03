//! Chunking.
//!
//! Two tiers, and the second one is why this works on every repo:
//!   1. tree-sitter: split at declaration boundaries, never mid-body.
//!   2. line windows: 40 lines, 10 of overlap — for Terraform, protobuf, YAML,
//!      Markdown, in-house DSLs, and every grammar we haven't added yet.
//!
//! A chunk carries a synthetic header (`path > ancestors > symbol`) because a
//! bare function body is nearly context-free to a retriever. The file's import
//! block is kept once per file rather than glued onto every chunk: repeating it
//! would make every chunk in a file look alike to BM25 and to an embedder.

use crate::lang::Lang;
use tree_sitter::{Node, Parser};

/// Above this, a declaration is split into its children instead of emitted whole.
pub const MAX_CHUNK_BYTES: usize = 3_000;
/// Window chunker geometry.
const WINDOW_LINES: usize = 40;
const WINDOW_STRIDE: usize = 30;
/// How much of a file's import block we keep for context assembly.
const MAX_PREAMBLE_BYTES: usize = 800;

#[derive(Debug, Clone)]
pub struct Chunk {
    pub symbol: Option<String>,
    pub kind: String,
    pub header: String,
    pub start_line: u32,
    pub end_line: u32,
    pub text: String,
    pub hash: String,
}

#[derive(Debug, Default)]
pub struct ParsedFile {
    pub preamble: String,
    pub chunks: Vec<Chunk>,
}

pub fn chunk_file(rel_path: &str, src: &str, lang: Option<Lang>, parser: &mut Parser) -> ParsedFile {
    match lang {
        Some(l) if parser.set_language(&l.ts_language()).is_ok() => {
            match parser.parse(src, None) {
                Some(tree) => syntax_chunks(rel_path, src, l, &tree),
                None => ParsedFile {
                    preamble: String::new(),
                    chunks: window_chunks(rel_path, src, 1, "text"),
                },
            }
        }
        _ => ParsedFile {
            preamble: String::new(),
            chunks: window_chunks(rel_path, src, 1, "text"),
        },
    }
}

fn syntax_chunks(rel_path: &str, src: &str, lang: Lang, tree: &tree_sitter::Tree) -> ParsedFile {
    let root = tree.root_node();
    let mut out = Vec::new();
    walk(rel_path, src, lang, root, &mut Vec::new(), &mut out);

    // Top-level code that no declaration covered: constants, config objects,
    // module-level script bodies. Cheap to catch, and often exactly what a
    // question about configuration is looking for.
    out.extend(gap_chunks(rel_path, src, &out));
    out.sort_by_key(|c| c.start_line);

    ParsedFile {
        preamble: collect_preamble(src, lang, root),
        chunks: out,
    }
}

fn walk(
    rel_path: &str,
    src: &str,
    lang: Lang,
    node: Node,
    ancestors: &mut Vec<String>,
    out: &mut Vec<Chunk>,
) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        let len = child.byte_range().len();
        // A config-format entry below the floor is left to the window chunker;
        // recursing past it is harmless, since its children are below the floor
        // too and the gap pass sweeps up whatever nothing claimed.
        if !(lang.is_chunk_node(&child, src) && len >= lang.min_chunk_bytes()) {
            walk(rel_path, src, lang, child, ancestors, out);
            continue;
        }

        // Always look inside first. Emitting the outermost declaration that
        // happens to fit in MAX_CHUNK_BYTES loses every member it contains —
        // which for languages whose units are small is nearly total. An
        // idiomatic Elixir module is well under the limit, so `defmodule`
        // would be the only symbol in the file and `create_user/1` would be
        // unreachable by the symbol generators.
        let label = lang
            .symbol_of(&child, src)
            .unwrap_or_else(|| child.kind().to_string());
        let before = out.len();
        ancestors.push(label);
        walk(rel_path, src, lang, child, ancestors, out);
        ancestors.pop();

        if out.len() > before {
            // Members claimed the body. Keep a short header for the container
            // itself so its own name stays searchable, without duplicating the
            // members' text into a second copy.
            let first_member = out[before..].iter().map(|c| c.start_line).min().unwrap_or(0);
            if let Some(h) = container_header(rel_path, src, lang, child, ancestors, first_member) {
                out.push(h);
            }
        } else if len <= MAX_CHUNK_BYTES {
            out.push(make_chunk(rel_path, src, lang, child, ancestors, child.kind()));
        } else {
            // A single enormous declaration with nothing chunkable inside.
            let start = child.start_position().row + 1;
            out.extend(window_chunks(rel_path, &src[child.byte_range()], start, child.kind()));
        }
    }
}

/// The declaration line of a container plus whatever precedes its first member
/// — docstring, attributes, aliases. Small on purpose: it exists to carry the
/// container's name and shape, not its contents.
fn container_header(
    rel_path: &str,
    src: &str,
    lang: Lang,
    node: Node,
    ancestors: &[String],
    first_member_line: u32,
) -> Option<Chunk> {
    const MAX_HEADER_LINES: u32 = 8;
    // A one-line `export class Foo {` is pure BM25 bait: short documents score
    // high, so a header carrying no information outranks the method that
    // answers the question. Containers whose name is all they have contribute
    // through the scope tokens on their members instead (see store.rs).
    const MIN_HEADER_LINES: u32 = 3;
    let start = node.start_position().row as u32 + 1;
    let end = if first_member_line > start {
        (first_member_line - 1).min(start + MAX_HEADER_LINES - 1)
    } else {
        start
    };
    if end + 1 < start + MIN_HEADER_LINES {
        return None;
    }
    let text: String = src
        .lines()
        .skip(start as usize - 1)
        .take((end - start + 1) as usize)
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        return None;
    }
    let symbol = lang.symbol_of(&node, src);
    Some(Chunk {
        header: header(rel_path, ancestors, symbol.as_deref()),
        symbol,
        kind: node.kind().to_string(),
        start_line: start,
        end_line: end,
        hash: hash(&text),
        text,
    })
}

fn make_chunk(
    rel_path: &str,
    src: &str,
    lang: Lang,
    node: Node,
    ancestors: &[String],
    kind: &str,
) -> Chunk {
    let symbol = lang.symbol_of(&node, src);
    let text = src[node.byte_range()].to_string();
    Chunk {
        header: header(rel_path, ancestors, symbol.as_deref()),
        symbol,
        kind: kind.to_string(),
        start_line: node.start_position().row as u32 + 1,
        end_line: node.end_position().row as u32 + 1,
        hash: hash(&text),
        text,
    }
}

fn header(rel_path: &str, ancestors: &[String], symbol: Option<&str>) -> String {
    let mut parts = vec![rel_path.to_string()];
    // `export class Foo` nests an export_statement around a class_declaration,
    // and both resolve to the same name — collapse the repeat.
    for a in ancestors {
        if parts.last().map(|p| p != a).unwrap_or(true) {
            parts.push(a.clone());
        }
    }
    if let Some(s) = symbol {
        if parts.last().map(|p| p != s).unwrap_or(true) {
            parts.push(s.to_string());
        }
    }
    parts.join(" > ")
}

fn collect_preamble(src: &str, lang: Lang, root: Node) -> String {
    let mut buf = String::new();
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        if lang.is_preamble_node(&child, src) {
            let text = &src[child.byte_range()];
            if buf.len() + text.len() > MAX_PREAMBLE_BYTES {
                break;
            }
            buf.push_str(text);
            buf.push('\n');
        }
    }
    buf
}

/// Line spans not covered by any emitted chunk.
fn gap_chunks(rel_path: &str, src: &str, covered: &[Chunk]) -> Vec<Chunk> {
    let total = src.lines().count();
    if total == 0 {
        return Vec::new();
    }
    let mut taken = vec![false; total + 2];
    for c in covered {
        for l in c.start_line as usize..=(c.end_line as usize).min(total) {
            taken[l] = true;
        }
    }

    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for line_no in 1..=total + 1 {
        let free = line_no <= total && !taken[line_no];
        match (free, start) {
            (true, None) => start = Some(line_no),
            (false, Some(s)) => {
                let span = &lines[s - 1..line_no - 1];
                let text = span.join("\n");
                // Ignore whitespace-only and one-liner gaps between declarations.
                if span.len() >= 3 && !text.trim().is_empty() {
                    out.extend(window_chunks(rel_path, &text, s, "top_level"));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Tier 2: works on anything that is text.
pub fn window_chunks(rel_path: &str, src: &str, line_offset: usize, kind: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = src.lines().collect();
    if lines.is_empty() || src.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let end = (i + WINDOW_LINES).min(lines.len());
        let text = lines[i..end].join("\n");
        if !text.trim().is_empty() {
            let start_line = (line_offset + i) as u32;
            out.push(Chunk {
                symbol: None,
                kind: kind.to_string(),
                header: format!("{rel_path}:{start_line}"),
                start_line,
                end_line: (line_offset + end - 1) as u32,
                hash: hash(&text),
                text,
            });
        }
        if end == lines.len() {
            break;
        }
        i += WINDOW_STRIDE;
    }
    out
}

pub fn hash(s: &str) -> String {
    blake3::hash(s.as_bytes()).to_hex()[..16].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(path: &str, src: &str, lang: Option<Lang>) -> ParsedFile {
        let mut p = Parser::new();
        chunk_file(path, src, lang, &mut p)
    }

    #[test]
    fn splits_rust_at_declarations() {
        let src = "use std::fmt;\n\nfn alpha() {\n    1;\n}\n\nfn beta() {\n    2;\n}\n";
        let out = parse("a.rs", src, Some(Lang::Rust));
        let syms: Vec<_> = out.chunks.iter().filter_map(|c| c.symbol.clone()).collect();
        assert!(syms.contains(&"alpha".to_string()), "got {syms:?}");
        assert!(syms.contains(&"beta".to_string()), "got {syms:?}");
        assert!(out.preamble.contains("use std::fmt"));
    }

    #[test]
    fn header_records_the_enclosing_path() {
        let src = "class Store {\n  get(k) { return k; }\n}\n";
        let out = parse("src/s.js", src, Some(Lang::JavaScript));
        let m = out
            .chunks
            .iter()
            .find(|c| c.symbol.as_deref() == Some("get"))
            .or_else(|| out.chunks.iter().find(|c| c.symbol.as_deref() == Some("Store")))
            .expect("expected a chunk");
        assert!(m.header.starts_with("src/s.js"), "got {}", m.header);
    }

    #[test]
    fn unknown_language_still_gets_chunked() {
        let src = (0..100).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let out = parse("main.tf", &src, None);
        assert!(out.chunks.len() >= 3, "expected windows, got {}", out.chunks.len());
        assert_eq!(out.chunks[0].start_line, 1);
    }

    #[test]
    fn windows_overlap_so_matches_never_straddle_a_seam() {
        let src = (0..80).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n");
        let out = window_chunks("x.txt", &src, 1, "text");
        assert!(out.len() >= 2);
        assert!(out[1].start_line <= out[0].end_line, "windows must overlap");
    }

    #[test]
    fn oversized_declaration_is_split_not_dropped() {
        let body: String = (0..400).map(|i| format!("    let x{i} = {i};\n")).collect();
        let src = format!("impl Big {{\n  fn huge() {{\n{body}  }}\n}}\n");
        let out = parse("big.rs", &src, Some(Lang::Rust));
        assert!(!out.chunks.is_empty());
        assert!(out.chunks.iter().all(|c| c.text.len() <= MAX_CHUNK_BYTES * 2));
    }
}
