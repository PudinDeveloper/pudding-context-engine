//! Indexing: discover, filter, hash, chunk, write.
//!
//! Change detection is content-addressed. A file is re-read only if its size or
//! mtime moved, and re-written only if its content hash actually changed — so
//! `touch`, a formatter that produces identical bytes, and a branch switch that
//! restores a previous state all cost nothing. That property is what makes the
//! watcher in phase 6 viable, and later it means an embedding keyed on
//! `chunks.hash` survives every edit that doesn't touch that chunk.

use anyhow::{Context, Result};
use ignore::WalkBuilder;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tree_sitter::Parser;

use crate::chunk::{chunk_file, hash as hash_str};
use crate::lang::Lang;
use crate::store::{FileUnit, Store};

/// Directories that are never source of truth. The `ignore` crate already
/// honours .gitignore; this catches the ones people forget to list.
const SKIP_DIRS: &[&str] = &[
    ".git", ".hg", ".svn", ".pudding", "node_modules", "target", "dist", "build", "out",
    "vendor", ".venv", "venv", "__pycache__", ".mypy_cache", ".pytest_cache", ".next",
    ".nuxt", ".svelte-kit", "Pods", "DerivedData", ".terraform", "coverage", ".gradle",
    ".idea", ".vscode", "bower_components", ".cargo", ".tox", "site-packages",
];

const SKIP_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "ico", "webp", "svg", "tiff", "avif", "pdf", "zip",
    "gz", "tgz", "bz2", "xz", "7z", "rar", "jar", "war", "class", "o", "a", "so", "dylib",
    "dll", "exe", "bin", "wasm", "pyc", "pyo", "woff", "woff2", "ttf", "otf", "eot", "mp3",
    "mp4", "mov", "avi", "webm", "wav", "flac", "psd", "sketch", "db", "sqlite", "parquet",
];

const SKIP_FILES: &[&str] = &[
    "package-lock.json", "yarn.lock", "pnpm-lock.yaml", "Cargo.lock", "poetry.lock",
    "composer.lock", "Gemfile.lock", "go.sum", "flake.lock", "bun.lockb",
];

pub struct IndexOptions {
    pub force: bool,
    pub max_file_bytes: u64,
    pub batch_files: usize,
    pub quiet: bool,
}

impl Default for IndexOptions {
    fn default() -> Self {
        IndexOptions { force: false, max_file_bytes: 1_048_576, batch_files: 512, quiet: false }
    }
}

#[derive(Debug, Default)]
pub struct IndexReport {
    pub seen: usize,
    pub unchanged: usize,
    pub indexed: usize,
    pub removed: usize,
    pub skipped: usize,
    pub chunks: usize,
    pub elapsed_ms: u128,
}

struct Candidate {
    abs: PathBuf,
    rel: String,
    size: u64,
}

pub fn index_repo(root: &Path, store: &mut Store, opts: &IndexOptions) -> Result<IndexReport> {
    let start = Instant::now();
    let mut report = IndexReport::default();
    let known = store.file_meta()?;

    // ---- discover -------------------------------------------------------
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut present: std::collections::HashSet<String> = std::collections::HashSet::new();

    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .add_custom_ignore_filename(".puddingignore")
        .filter_entry(|e| {
            !e.file_name()
                .to_str()
                .map(|n| SKIP_DIRS.contains(&n))
                .unwrap_or(false)
        })
        .build();

    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let abs = entry.path().to_path_buf();
        let rel = match abs.strip_prefix(root).ok().and_then(|p| p.to_str()) {
            Some(r) => r.replace('\\', "/"),
            None => continue,
        };
        report.seen += 1;

        if skip_by_name(&abs) {
            report.skipped += 1;
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() == 0 || meta.len() > opts.max_file_bytes {
            report.skipped += 1;
            continue;
        }
        present.insert(rel.clone());

        // Fast path: same size, and untouched since we last indexed it.
        if !opts.force {
            if let Some((_, size, indexed_at)) = known.get(&rel) {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(i64::MAX);
                if *size == meta.len() && mtime <= *indexed_at {
                    report.unchanged += 1;
                    continue;
                }
            }
        }
        candidates.push(Candidate { abs, rel, size: meta.len() });
    }

    // ---- read, hash, chunk (parallel) → write (batched, serial) ---------
    let total = candidates.len();
    for (batch_no, batch) in candidates.chunks(opts.batch_files).enumerate() {
        let units: Vec<FileUnit> = batch
            .par_iter()
            .map_init(Parser::new, |parser, cand| process(cand, &known, opts.force, parser))
            .flatten()
            .collect();

        report.indexed += units.len();
        report.chunks += units.iter().map(|u| u.chunks.len()).sum::<usize>();
        store.write_batch(units)?;

        if !opts.quiet && total > 2_000 {
            let done = ((batch_no + 1) * opts.batch_files).min(total);
            eprint!("\r  indexing {done}/{total} files…");
        }
    }
    if !opts.quiet && total > 2_000 {
        eprintln!("\r  indexing {total}/{total} files… done");
    }

    // ---- prune deleted files -------------------------------------------
    let gone: Vec<String> = known
        .keys()
        .filter(|p| !present.contains(*p))
        .cloned()
        .collect();
    if !gone.is_empty() {
        report.removed = store.delete_files(&gone)?;
    }

    store.set_meta("last_indexed", &crate::store::now_secs().to_string())?;
    store.set_meta("root", &root.display().to_string())?;
    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

/// Returns None when the file is unreadable, binary, or unchanged.
fn process(
    cand: &Candidate,
    known: &std::collections::HashMap<String, (String, u64, i64)>,
    force: bool,
    parser: &mut Parser,
) -> Option<FileUnit> {
    let bytes = std::fs::read(&cand.abs).ok()?;
    if looks_binary(&bytes) {
        return None;
    }
    let src = String::from_utf8(bytes).ok()?;
    if looks_minified(&src) {
        return None;
    }

    let hash = hash_str(&src);
    if !force {
        if let Some((prev, _, _)) = known.get(&cand.rel) {
            if *prev == hash {
                return None; // mtime moved but content didn't
            }
        }
    }

    let lang = Lang::from_path(&cand.abs);
    let parsed = chunk_file(&cand.rel, &src, lang, parser);
    Some(FileUnit {
        path: cand.rel.clone(),
        hash,
        lang: lang.map(|l| l.name().to_string()),
        size: cand.size,
        lines: src.lines().count() as u32,
        preamble: parsed.preamble,
        chunks: parsed.chunks,
    })
}

fn skip_by_name(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if SKIP_FILES.contains(&name) || name.ends_with(".min.js") || name.ends_with(".min.css") {
            return true;
        }
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SKIP_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|b| *b == 0)
}

/// Generated bundles blow up the index and are never what anyone is looking for.
fn looks_minified(src: &str) -> bool {
    if src.len() < 20_000 {
        return false;
    }
    let lines = src.lines().count().max(1);
    src.len() / lines > 200
}

/// Whether the working tree has moved since `since`, decided as cheaply as
/// possible.
#[derive(Debug, PartialEq, Eq)]
pub enum Freshness {
    /// No tracked file is newer than the index.
    Fresh,
    /// This file is newer — returned on the first one found, so the common case
    /// exits early instead of walking the whole tree.
    Stale(PathBuf),
    /// The tree is larger than `max_files`; we declined to walk it rather than
    /// make a status call cost seconds.
    Unknown,
}

pub fn freshness_since(root: &Path, since: i64, max_files: usize) -> Freshness {
    let mut seen = 0usize;
    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .add_custom_ignore_filename(".puddingignore")
        .filter_entry(|e| {
            !e.file_name()
                .to_str()
                .map(|n| SKIP_DIRS.contains(&n))
                .unwrap_or(false)
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if skip_by_name(entry.path()) {
            continue;
        }
        seen += 1;
        if seen > max_files {
            return Freshness::Unknown;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        if let Some(mtime) = mtime {
            if mtime > since {
                return Freshness::Stale(entry.path().to_path_buf());
            }
        }
    }
    Freshness::Fresh
}

/// Re-index a known set of paths — the entry point the file watcher will call.
/// Exercised by tests today; wired to `notify` in phase 6.
#[allow(dead_code)]
pub fn index_paths(root: &Path, store: &mut Store, paths: &[PathBuf]) -> Result<IndexReport> {
    let mut report = IndexReport::default();
    let known = store.file_meta()?;
    let mut units = Vec::new();
    let mut gone = Vec::new();
    let mut parser = Parser::new();

    for abs in paths {
        let rel = abs
            .strip_prefix(root)
            .ok()
            .and_then(|p| p.to_str())
            .map(|r| r.replace('\\', "/"))
            .with_context(|| format!("{} is outside {}", abs.display(), root.display()))?;
        report.seen += 1;

        if !abs.exists() {
            gone.push(rel);
            continue;
        }
        if skip_by_name(abs) {
            report.skipped += 1;
            continue;
        }
        let size = abs.metadata().map(|m| m.len()).unwrap_or(0);
        let cand = Candidate { abs: abs.clone(), rel, size };
        match process(&cand, &known, false, &mut parser) {
            Some(u) => {
                report.chunks += u.chunks.len();
                units.push(u);
            }
            None => report.unchanged += 1,
        }
    }

    report.indexed = units.len();
    store.write_batch(units)?;
    if !gone.is_empty() {
        report.removed = store.delete_files(&gone)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pudding-idx-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn indexes_then_skips_unchanged_files() -> Result<()> {
        let root = scratch("incremental");
        std::fs::write(root.join("a.rs"), "fn alpha() { let x = 1; }\n")?;
        std::fs::write(root.join("b.py"), "def beta():\n    return 2\n")?;
        std::fs::create_dir_all(root.join("node_modules"))?;
        std::fs::write(root.join("node_modules/junk.js"), "function junk(){}\n")?;

        let mut store = Store::open(&root)?;
        let r1 = index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        assert_eq!(r1.indexed, 2, "should index a.rs and b.py, not node_modules");
        assert!(r1.chunks >= 2);

        let r2 = index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        assert_eq!(r2.indexed, 0, "second pass must be a no-op");
        assert_eq!(store.stats()?.files, 2);

        std::fs::remove_file(root.join("b.py"))?;
        let r3 = index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        assert_eq!(r3.removed, 1);
        assert_eq!(store.stats()?.files, 1);

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn indexes_languages_with_no_grammar() -> Result<()> {
        let root = scratch("nogrammar");
        let tf = (0..60).map(|i| format!("variable \"v{i}\" {{ default = {i} }}")).collect::<Vec<_>>().join("\n");
        std::fs::write(root.join("main.tf"), tf)?;

        let mut store = Store::open(&root)?;
        let r = index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        assert_eq!(r.indexed, 1);
        assert!(r.chunks >= 2, "expected window chunks, got {}", r.chunks);
        assert!(!store.search_fts("\"variable\"", 5)?.is_empty());

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn ignores_binaries_and_lockfiles() -> Result<()> {
        let root = scratch("filters");
        std::fs::write(root.join("real.go"), "package main\nfunc main() {}\n")?;
        std::fs::write(root.join("Cargo.lock"), "[[package]]\nname = \"x\"\n")?;
        std::fs::write(root.join("blob.bin"), [0u8, 1, 2, 3])?;
        std::fs::write(root.join("noext"), vec![0u8; 64])?;

        let mut store = Store::open(&root)?;
        index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        assert_eq!(store.stats()?.files, 1);

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }
}
