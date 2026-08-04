//! Storage: SQLite for everything.
//!
//! One file at `.pudding/index.db`. FTS5 over an external-content table gives
//! BM25 without duplicating chunk text. The vector index (phase 3) lands beside
//! this as a `vectors` table plus an on-disk HNSW graph; the `chunks.hash`
//! column is already the join key, so embeddings survive edits and branch
//! switches that don't change a chunk's bytes.

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::chunk::Chunk;

pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS files (
    id         INTEGER PRIMARY KEY,
    path       TEXT NOT NULL UNIQUE,
    hash       TEXT NOT NULL,
    lang       TEXT,
    size       INTEGER NOT NULL,
    lines      INTEGER NOT NULL,
    preamble   TEXT NOT NULL DEFAULT '',
    indexed_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS chunks (
    id         INTEGER PRIMARY KEY,
    file_id    INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    hash       TEXT NOT NULL,
    path       TEXT NOT NULL,
    symbol     TEXT,
    kind       TEXT NOT NULL,
    header     TEXT NOT NULL,
    start_line INTEGER NOT NULL,
    end_line   INTEGER NOT NULL,
    text       TEXT NOT NULL,
    tokens     TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS chunks_file_idx   ON chunks(file_id);
CREATE INDEX IF NOT EXISTS chunks_hash_idx   ON chunks(hash);
CREATE INDEX IF NOT EXISTS chunks_symbol_idx ON chunks(symbol);

CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(
    symbol,
    path,
    text,
    tokens,
    content='chunks',
    content_rowid='id',
    tokenize="unicode61 remove_diacritics 2 tokenchars '_$'"
);

CREATE TRIGGER IF NOT EXISTS chunks_ai AFTER INSERT ON chunks BEGIN
    INSERT INTO chunks_fts(rowid, symbol, path, text, tokens)
    VALUES (new.id, new.symbol, new.path, new.text, new.tokens);
END;

CREATE TRIGGER IF NOT EXISTS chunks_ad AFTER DELETE ON chunks BEGIN
    INSERT INTO chunks_fts(chunks_fts, rowid, symbol, path, text, tokens)
    VALUES ('delete', old.id, old.symbol, old.path, old.text, old.tokens);
END;

CREATE TRIGGER IF NOT EXISTS chunks_au AFTER UPDATE ON chunks BEGIN
    INSERT INTO chunks_fts(chunks_fts, rowid, symbol, path, text, tokens)
    VALUES ('delete', old.id, old.symbol, old.path, old.text, old.tokens);
    INSERT INTO chunks_fts(rowid, symbol, path, text, tokens)
    VALUES (new.id, new.symbol, new.path, new.text, new.tokens);
END;
"#;

/// Everything the writer needs to (re)index one file.
pub struct FileUnit {
    pub path: String,
    pub hash: String,
    pub lang: Option<String>,
    pub size: u64,
    pub lines: u32,
    pub preamble: String,
    pub chunks: Vec<Chunk>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub path: String,
    pub symbol: Option<String>,
    pub kind: String,
    pub header: String,
    pub start_line: u32,
    pub end_line: u32,
    pub text: String,
    pub score: f64,
}

#[derive(Debug, Default)]
pub struct Stats {
    pub files: i64,
    pub chunks: i64,
    pub bytes: i64,
    pub langs: Vec<(String, i64)>,
    pub indexed_at: Option<i64>,
}

pub struct Store {
    conn: Connection,
    pub db_path: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Store> {
        let dir = root.join(".pudding");
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("creating {}", dir.display()))?;
        let db_path = dir.join("index.db");
        let conn = Connection::open(&db_path)
            .with_context(|| format!("opening {}", db_path.display()))?;

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -64000;
             PRAGMA foreign_keys = ON;",
        )?;
        conn.execute_batch(SCHEMA)?;

        let store = Store { conn, db_path };
        store.set_meta("schema_version", &SCHEMA_VERSION.to_string())?;
        Ok(store)
    }

    /// Read-only-in-spirit reader for another repository's index.
    ///
    /// Does not create the directory and does not apply the schema — this opens
    /// somebody else's database and must not migrate it. It is opened
    /// read-write rather than with SQLITE_OPEN_READ_ONLY on purpose: a database
    /// with an uncheckpointed WAL needs write access to recover it, and a
    /// truly read-only handle would fail. `immutable=1` would "work" by
    /// ignoring the WAL entirely, which is worse than failing — it would report
    /// a populated index as empty.
    pub fn open_reader(root: &Path) -> Result<Store> {
        let db_path = root.join(".pudding").join("index.db");
        anyhow::ensure!(db_path.exists(), "no index at {}", db_path.display());
        let conn = Connection::open(&db_path)
            .with_context(|| format!("opening {}", db_path.display()))?;
        // Explicit: rusqlite's default is 5000 ms and documented as subject to
        // change. A user-facing status panel must not stall for five seconds
        // because an indexer happened to be writing.
        conn.execute_batch("PRAGMA busy_timeout = 2000;")?;
        Ok(Store { conn, db_path })
    }

    pub fn open_existing(root: &Path) -> Result<Store> {
        let db_path = root.join(".pudding").join("index.db");
        anyhow::ensure!(
            db_path.exists(),
            "no index at {} — run `pudding index` first",
            db_path.display()
        );
        Store::open(root)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// path -> (hash, size, indexed_at). Size and timestamp drive the fast path
    /// that lets a rescan skip reading a file at all.
    pub fn file_meta(&self) -> Result<HashMap<String, (String, u64, i64)>> {
        let mut stmt = self.conn.prepare("SELECT path, hash, size, indexed_at FROM files")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)?),
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (p, v) = row?;
            map.insert(p, v);
        }
        Ok(map)
    }

    pub fn write_batch(&mut self, units: Vec<FileUnit>) -> Result<()> {
        let now = now_secs();
        let tx = self.conn.transaction()?;
        {
            let mut del = tx.prepare("DELETE FROM files WHERE path = ?1")?;
            let mut ins_file = tx.prepare(
                "INSERT INTO files(path, hash, lang, size, lines, preamble, indexed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            let mut ins_chunk = tx.prepare(
                "INSERT INTO chunks(file_id, hash, path, symbol, kind, header,
                                    start_line, end_line, text, tokens)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;

            for u in units {
                del.execute(params![u.path])?;
                ins_file.execute(params![
                    u.path,
                    u.hash,
                    u.lang,
                    u.size as i64,
                    u.lines as i64,
                    u.preamble,
                    now
                ])?;
                let file_id = tx.last_insert_rowid();
                for c in u.chunks {
                    // Fold the enclosing scope into the sub-token field so a
                    // container is findable through its members. This replaces
                    // emitting a chunk per container name, which produced tiny
                    // high-BM25 chunks that displaced the real answers.
                    let scope = c.header.split_once(" > ").map(|(_, s)| s).unwrap_or("");
                    let named_scope = match &c.symbol {
                        Some(sym) => format!("{scope} {sym}"),
                        None => scope.to_string(),
                    };
                    let tokens = split_identifiers(&c.text, Some(&named_scope));
                    ins_chunk.execute(params![
                        file_id,
                        c.hash,
                        u.path,
                        c.symbol,
                        c.kind,
                        c.header,
                        c.start_line as i64,
                        c.end_line as i64,
                        c.text,
                        tokens,
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_files(&mut self, paths: &[String]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        {
            let mut del = tx.prepare("DELETE FROM files WHERE path = ?1")?;
            for p in paths {
                n += del.execute(params![p])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// BM25 over the FTS index. Column weights favour a symbol-name hit over a
    /// body mention, and treat the sub-token field as weak evidence.
    pub fn search_fts(&self, match_expr: &str, limit: usize) -> Result<Vec<Hit>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.path, c.symbol, c.kind, c.header, c.start_line, c.end_line, c.text,
                    bm25(chunks_fts, 10.0, 3.0, 1.0, 0.6) AS score
             FROM chunks_fts
             JOIN chunks c ON c.id = chunks_fts.rowid
             WHERE chunks_fts MATCH ?1
             ORDER BY score
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![match_expr, limit as i64], |r| {
            Ok(Hit {
                path: r.get(0)?,
                symbol: r.get(1)?,
                kind: r.get(2)?,
                header: r.get(3)?,
                start_line: r.get(4)?,
                end_line: r.get(5)?,
                text: r.get(6)?,
                score: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Exact-ish symbol lookup. Cheap, high precision, and the thing plain
    /// vector search is worst at.
    pub fn search_symbol(&self, name: &str, limit: usize) -> Result<Vec<Hit>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, symbol, kind, header, start_line, end_line, text
             FROM chunks
             WHERE symbol = ?1 COLLATE NOCASE
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![name, limit as i64], |r| {
            Ok(Hit {
                path: r.get(0)?,
                symbol: r.get(1)?,
                kind: r.get(2)?,
                header: r.get(3)?,
                start_line: r.get(4)?,
                end_line: r.get(5)?,
                text: r.get(6)?,
                score: 0.0,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Substring match on declaration names: catches `getUserSession` for a
    /// query of "session" without depending on the tokenizer's split.
    pub fn search_symbol_like(&self, term: &str, limit: usize) -> Result<Vec<Hit>> {
        let pattern = format!("%{}%", term.replace('%', "").replace('_', ""));
        let mut stmt = self.conn.prepare(
            "SELECT path, symbol, kind, header, start_line, end_line, text
             FROM chunks
             WHERE symbol IS NOT NULL AND symbol LIKE ?1 COLLATE NOCASE
             ORDER BY LENGTH(symbol)
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, limit as i64], |r| {
            Ok(Hit {
                path: r.get(0)?,
                symbol: r.get(1)?,
                kind: r.get(2)?,
                header: r.get(3)?,
                start_line: r.get(4)?,
                end_line: r.get(5)?,
                text: r.get(6)?,
                score: 0.0,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// How many chunks a symbol term matches. Drives the specificity weighting
    /// in fusion: matching `webhook` means something, matching `setup` does not.
    pub fn symbol_df(&self, term: &str, exact: bool) -> Result<i64> {
        let sql = if exact {
            "SELECT COUNT(*) FROM chunks WHERE symbol = ?1 COLLATE NOCASE"
        } else {
            "SELECT COUNT(*) FROM chunks WHERE symbol LIKE ?1 COLLATE NOCASE"
        };
        let arg = if exact {
            term.to_string()
        } else {
            format!("%{}%", term.replace('%', "").replace('_', ""))
        };
        Ok(self.conn.query_row(sql, params![arg], |r| r.get(0))?)
    }

    pub fn preamble_for(&self, path: &str) -> Result<String> {
        Ok(self
            .conn
            .query_row(
                "SELECT preamble FROM files WHERE path = ?1",
                params![path],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn stats(&self) -> Result<Stats> {
        let files: i64 = self.conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
        let chunks: i64 = self.conn.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?;
        let bytes: i64 = self
            .conn
            .query_row("SELECT COALESCE(SUM(size), 0) FROM files", [], |r| r.get(0))?;
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(lang, 'other'), COUNT(*) FROM files
             GROUP BY 1 ORDER BY 2 DESC LIMIT 12",
        )?;
        let langs = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let indexed_at = self
            .conn
            .query_row("SELECT MAX(indexed_at) FROM files", [], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(Stats { files, chunks, bytes, langs, indexed_at })
    }
}

/// `handleCheckoutV2` / `handle_checkout` -> "handle checkout v2".
///
/// Without this, a search for "checkout" misses `handleCheckout` entirely:
/// FTS tokenizers treat it as one opaque token. Indexing the split form in a
/// separate, low-weight column keeps exact-identifier search precise while
/// letting natural-language queries land.
pub fn split_identifiers(text: &str, symbol: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let push = |w: &str, out: &mut Vec<String>, seen: &mut std::collections::HashSet<String>| {
        if w.len() < 2 || w.len() > 40 {
            return;
        }
        let lower = w.to_ascii_lowercase();
        if seen.insert(lower.clone()) {
            out.push(lower);
        }
    };

    let source = match symbol {
        Some(s) => format!("{s} {text}"),
        None => text.to_string(),
    };

    for word in source.split(|c: char| !c.is_alphanumeric() && c != '_') {
        for part in word.split('_') {
            if part.is_empty() {
                continue;
            }
            // camelCase / PascalCase / HTTPServer boundaries
            let chars: Vec<char> = part.chars().collect();
            let mut start = 0;
            for i in 1..chars.len() {
                let boundary = (chars[i].is_uppercase() && chars[i - 1].is_lowercase())
                    || (chars[i].is_uppercase()
                        && chars[i - 1].is_uppercase()
                        && i + 1 < chars.len()
                        && chars[i + 1].is_lowercase())
                    || (chars[i].is_ascii_digit() && !chars[i - 1].is_ascii_digit());
                if boundary {
                    push(&chars[start..i].iter().collect::<String>(), &mut out, &mut seen);
                    start = i;
                }
            }
            push(&chars[start..].iter().collect::<String>(), &mut out, &mut seen);
        }
        if out.len() > 400 {
            break;
        }
    }
    out.join(" ")
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_camel_and_snake_case() {
        let t = split_identifiers("handleCheckoutV2 refund_policy HTTPServer", None);
        for expected in ["handle", "checkout", "refund", "policy", "http", "server"] {
            assert!(t.split(' ').any(|w| w == expected), "{expected:?} missing from {t:?}");
        }
    }

    #[test]
    fn roundtrips_a_chunk_through_fts() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("pudding-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let mut store = Store::open(&dir)?;

        store.write_batch(vec![FileUnit {
            path: "src/pay.rs".into(),
            hash: "h1".into(),
            lang: Some("rust".into()),
            size: 42,
            lines: 3,
            preamble: "use crate::db;".into(),
            chunks: vec![Chunk {
                symbol: Some("issueRefund".into()),
                kind: "function_item".into(),
                header: "src/pay.rs > issueRefund".into(),
                start_line: 1,
                end_line: 3,
                text: "fn issueRefund(order: Order) { db::mark(order); }".into(),
                hash: "c1".into(),
            }],
        }])?;

        // Exact identifier.
        assert_eq!(store.search_fts("\"issueRefund\"", 10)?.len(), 1);
        // Sub-token, via the split column — this is the case that fails without it.
        assert_eq!(store.search_fts("\"refund\"", 10)?.len(), 1);
        // Symbol lookup.
        assert_eq!(store.search_symbol("issuerefund", 10)?.len(), 1);

        let s = store.stats()?;
        assert_eq!((s.files, s.chunks), (1, 1));

        // Reindexing the same path replaces rather than duplicates.
        store.write_batch(vec![FileUnit {
            path: "src/pay.rs".into(),
            hash: "h2".into(),
            lang: Some("rust".into()),
            size: 10,
            lines: 1,
            preamble: String::new(),
            chunks: vec![],
        }])?;
        assert_eq!(store.stats()?.chunks, 0);
        assert_eq!(store.search_fts("\"refund\"", 10)?.len(), 0, "FTS must follow deletes");

        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }
}
