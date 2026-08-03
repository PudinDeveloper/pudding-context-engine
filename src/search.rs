//! Retrieval.
//!
//! Three candidate generators, fused with reciprocal rank fusion:
//!   - a strict AND query      (high precision when it returns anything)
//!   - a loose OR query        (recall; carries the natural-language cases)
//!   - exact symbol lookup     (identifiers, which lexical scoring underweights)
//!
//! RRF is used rather than score blending on purpose: BM25 scores and, later,
//! cosine similarities are not on comparable scales, and normalising them is a
//! per-corpus tuning job. Rank fusion needs no tuning and is the right seam to
//! add the vector generator (phase 3) and the reranker (phase 4) behind.

use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::store::{split_identifiers, Hit, Store};

/// How many candidates each generator proposes, independent of how many results
/// the caller asks to see.
///
/// This used to be `(limit * 10).clamp(50, 300)`, which tied *retrieval* to a
/// *display* parameter: `-l 40` tripled the pool relative to the `-l 10` the CLI
/// and MCP server use by default, so a result measured at one limit did not
/// reproduce at the other. It silently invalidated benchmark numbers — a
/// candidate change once looked like a clean win at `-l 40` and did nothing at
/// `-l 10`. Retrieval must not depend on how much of it you choose to look at.
const CANDIDATE_POOL: usize = 300;
/// RRF damping. 60 is the value from the original paper and behaves well here.
const RRF_K: f64 = 60.0;
/// Per-generator vote weight. Weighted RRF keeps the no-normalisation property
/// while letting a weak generator stay weak: a substring hit on `setup` inside
/// `setupPreCommit` is real evidence, but it is not worth as much as an exact
/// symbol match or agreement between the lexical queries.
const W_AND: f64 = 1.00;
const W_OR: f64 = 0.90;
const W_SYMBOL: f64 = 1.30;
const W_SYMBOL_FUZZY: f64 = 0.40;
/// Substring symbol matching below this length is noise ("id", "get", "set").
const MIN_FUZZY_TERM: usize = 4;
/// Document frequency at which a term is worth half its full vote.
const DF_HALF_LIFE: f64 = 12.0;

/// Saturating inverse document frequency, in (0, 1].
///
/// Plain `ln(N/df)` does not separate these cases hard enough at code scale:
/// across 11k chunks, a term naming 5 symbols and one naming 60 land within
/// 25% of each other, and the generic term still wins on rank position.
fn specificity(df: i64) -> f64 {
    1.0 / (1.0 + (df.max(0) as f64) / DF_HALF_LIFE)
}
/// Rough bytes-per-token for budget accounting. Code sits near 3.5.
const BYTES_PER_TOKEN: usize = 4;
/// Merge two hits in the same file when they are this close.
const MERGE_GAP_LINES: u32 = 4;

const STOPWORDS: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "do", "does", "did", "how",
    "what", "where", "when", "why", "which", "who", "we", "i", "you", "it", "its", "in", "on",
    "of", "to", "for", "and", "or", "but", "this", "that", "these", "those", "with", "from",
    "can", "could", "should", "would", "there", "here", "our", "my", "me", "us", "if", "as",
    "at", "by", "so", "not", "no", "yes", "please", "find", "show",
];

pub struct SearchOptions {
    pub limit: usize,
    pub token_budget: usize,
    pub path_prefix: Option<String>,
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions { limit: 10, token_budget: 6_000, path_prefix: None }
    }
}

#[derive(Debug, Clone)]
pub struct Scored {
    pub hit: Hit,
    pub score: f64,
    pub sources: Vec<&'static str>,
}

pub fn search(store: &Store, query: &str, opts: &SearchOptions) -> Result<Vec<Scored>> {
    let terms = terms_of(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }

    // Candidate pools are deliberately wide; fusion and (later) the reranker
    // do the narrowing. Depth is independent of `limit` — see CANDIDATE_POOL.
    let pool = CANDIDATE_POOL.max(opts.limit);
    let mut ranked: Vec<(&'static str, f64, Vec<Hit>)> = Vec::new();

    if terms.len() > 1 {
        let and_expr = terms
            .iter()
            .map(|t| quote(t))
            .collect::<Vec<_>>()
            .join(" AND ");
        ranked.push(("and", W_AND, store.search_fts(&and_expr, pool)?));
    }

    let or_expr = expand_terms(&terms)
        .iter()
        .map(|t| quote(t))
        .collect::<Vec<_>>()
        .join(" OR ");
    ranked.push(("or", W_OR, store.search_fts(&or_expr, pool)?));

    // One generator per (term, mode), each weighted by how discriminating that
    // term is. A term that names 200 symbols is a category, not a target.
    for t in &terms {
        if !looks_like_identifier(t) {
            continue;
        }
        let exact = store.search_symbol(t, 10)?;
        if !exact.is_empty() {
            let w = W_SYMBOL * specificity(store.symbol_df(t, true)?);
            ranked.push(("symbol", w, exact));
        }
        if t.len() >= MIN_FUZZY_TERM {
            let fuzzy = store.search_symbol_like(t, 8)?;
            if !fuzzy.is_empty() {
                let w = W_SYMBOL_FUZZY * specificity(store.symbol_df(t, false)?);
                ranked.push(("symbol~", w, fuzzy));
            }
        }
    }

    // ---- reciprocal rank fusion ----------------------------------------
    let mut fused: HashMap<String, Scored> = HashMap::new();
    for (source, weight, hits) in ranked {
        for (rank, hit) in hits.into_iter().enumerate() {
            if let Some(prefix) = &opts.path_prefix {
                if !hit.path.starts_with(prefix.as_str()) {
                    continue;
                }
            }
            let key = format!("{}:{}", hit.path, hit.start_line);
            let contribution = weight / (RRF_K + rank as f64 + 1.0);
            fused
                .entry(key)
                .and_modify(|s| {
                    s.score += contribution;
                    s.sources.push(source);
                })
                .or_insert(Scored { hit, score: contribution, sources: vec![source] });
        }
    }

    // Structural priors. Lexical scoring alone hands the top of the list to
    // prose: a design doc says "authentication" fifteen times in English while
    // the code that does it says `verifySession`. These reweight toward the
    // implementation without hiding docs when docs are what was asked for.
    let intent = Intent::of(query);
    let mut out: Vec<Scored> = fused
        .into_values()
        .map(|mut s| {
            s.score *= prior(&s.hit, &terms, &intent);
            s
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.hit.path.cmp(&b.hit.path))
            .then_with(|| a.hit.start_line.cmp(&b.hit.start_line))
    });
    out.truncate(opts.limit);
    Ok(out)
}

/// Assemble retrieved chunks into something a model can read: adjacent hits in
/// the same file merged into one span, each file's import block shown once.
pub fn pack(store: &Store, root: &Path, hits: &[Scored], token_budget: usize) -> Result<String> {
    let mut by_file: Vec<(String, Vec<(u32, u32)>)> = Vec::new();
    for s in hits {
        match by_file.iter_mut().find(|(p, _)| *p == s.hit.path) {
            Some((_, spans)) => spans.push((s.hit.start_line, s.hit.end_line)),
            None => by_file.push((s.hit.path.clone(), vec![(s.hit.start_line, s.hit.end_line)])),
        }
    }

    let mut budget = token_budget * BYTES_PER_TOKEN;
    let mut out = String::new();

    for (path, mut spans) in by_file {
        spans.sort();
        let merged = merge_spans(&mut spans);
        let preamble = store.preamble_for(&path).unwrap_or_default();
        let source = std::fs::read_to_string(root.join(&path)).ok();

        for (start, end) in merged {
            let body = match &source {
                Some(text) => slice_lines(text, start, end),
                None => hits
                    .iter()
                    .find(|s| s.hit.path == path && s.hit.start_line == start)
                    .map(|s| s.hit.text.clone())
                    .unwrap_or_default(),
            };
            if body.trim().is_empty() {
                continue;
            }

            let mut block = format!("### {path}:{start}-{end}\n");
            if !preamble.trim().is_empty() {
                block.push_str("<!-- file imports -->\n```\n");
                block.push_str(preamble.trim());
                block.push_str("\n```\n");
            }
            block.push_str("```\n");
            block.push_str(&body);
            block.push_str("\n```\n\n");

            if block.len() > budget {
                out.push_str(&format!("… context budget reached; {path} truncated\n"));
                return Ok(out);
            }
            budget -= block.len();
            out.push_str(&block);
        }
    }
    Ok(out)
}

/// What the asker seems to want, inferred from the query alone. Used only to
/// switch off the corresponding demotion — never to filter.
struct Intent {
    docs: bool,
    tests: bool,
}

impl Intent {
    fn of(query: &str) -> Intent {
        let q = query.to_ascii_lowercase();
        Intent {
            docs: ["doc", "docs", "documentation", "readme", "guide", "tutorial", "changelog"]
                .iter()
                .any(|w| q.split(|c: char| !c.is_alphanumeric()).any(|t| t == *w)),
            tests: ["test", "tests", "spec", "specs", "fixture", "mock"]
                .iter()
                .any(|w| q.split(|c: char| !c.is_alphanumeric()).any(|t| t == *w)),
        }
    }
}

fn prior(hit: &Hit, terms: &[String], intent: &Intent) -> f64 {
    let mut p = 1.0;

    // A named declaration is a better answer than an arbitrary 40-line window.
    if hit.symbol.is_some() {
        p *= 1.20;
    }
    // The query names this declaration — strong signal, and the one thing
    // BM25 over a body of text is worst at.
    if let Some(sym) = &hit.symbol {
        let lower = sym.to_ascii_lowercase();
        if terms.iter().any(|t| lower.contains(&t.to_ascii_lowercase())) {
            p *= 1.60;
        }
    }
    // The path is evidence in its own right. `packages/supabase/src/clients/`
    // answers "supabase client" even when no line inside says either word —
    // people organise repos by the vocabulary they later search with.
    let lower_path = hit.path.to_ascii_lowercase();
    let path_matches = terms
        .iter()
        .filter(|t| t.len() >= 3 && lower_path.contains(&t.to_ascii_lowercase()))
        .count()
        .min(3);
    p *= 1.0 + 0.35 * path_matches as f64;

    if is_prose(&hit.path) && !intent.docs {
        p *= 0.60;
    }
    if is_test(&hit.path) && !intent.tests {
        p *= 0.75;
    }
    p
}

fn is_prose(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("");
    matches!(ext, "md" | "mdx" | "mdoc" | "rst" | "adoc" | "txt")
        || path.starts_with("docs/")
        || path.contains("/docs/")
}

fn is_test(path: &str) -> bool {
    path.contains("/test/")
        || path.contains("/tests/")
        || path.contains("/__tests__/")
        || path.contains("_test.")
        || path.contains(".test.")
        || path.contains(".spec.")
        || path.contains("_spec.")
}

pub fn repo_root(store: &Store, fallback: &Path) -> PathBuf {
    store
        .get_meta("root")
        .ok()
        .flatten()
        .map(PathBuf::from)
        .unwrap_or_else(|| fallback.to_path_buf())
}

fn merge_spans(spans: &mut [(u32, u32)]) -> Vec<(u32, u32)> {
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for &(start, end) in spans.iter() {
        match merged.last_mut() {
            Some(last) if start <= last.1 + MERGE_GAP_LINES => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

fn slice_lines(text: &str, start: u32, end: u32) -> String {
    text.lines()
        .skip(start.saturating_sub(1) as usize)
        .take((end.saturating_sub(start) + 1) as usize)
        .collect::<Vec<_>>()
        .join("\n")
}

fn terms_of(query: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    query
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .filter(|t| !STOPWORDS.contains(&t.to_ascii_lowercase().as_str()))
        .filter(|t| seen.insert(t.to_ascii_lowercase()))
        .map(|t| t.to_string())
        .take(24)
        .collect()
}

/// Add sub-tokens of compound identifiers so `handleCheckout` in a query also
/// matches chunks that only say `checkout`, and vice versa.
fn expand_terms(terms: &[String]) -> Vec<String> {
    let mut out: Vec<String> = terms.to_vec();
    let mut seen: std::collections::HashSet<String> =
        terms.iter().map(|t| t.to_ascii_lowercase()).collect();
    for t in terms {
        for part in split_identifiers(t, None).split(' ') {
            if part.len() >= 3 && seen.insert(part.to_string()) {
                out.push(part.to_string());
            }
        }
    }
    out
}

fn looks_like_identifier(t: &str) -> bool {
    t.len() >= 3
        && t.chars().next().map(|c| c.is_alphabetic() || c == '_').unwrap_or(false)
        && t.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// FTS5 string literal: wrap in quotes, double any internal quote.
fn quote(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::Chunk;
    use crate::store::FileUnit;

    fn fixture(name: &str) -> Result<(PathBuf, Store)> {
        let root = std::env::temp_dir()
            .join(format!("pudding-search-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let mut store = Store::open(&root)?;

        let mk = |path: &str, symbol: &str, text: &str| FileUnit {
            path: path.into(),
            hash: crate::chunk::hash(text),
            lang: Some("rust".into()),
            size: text.len() as u64,
            lines: text.lines().count() as u32,
            preamble: "use crate::db;".into(),
            chunks: vec![Chunk {
                symbol: Some(symbol.into()),
                kind: "function_item".into(),
                header: format!("{path} > {symbol}"),
                start_line: 1,
                end_line: text.lines().count().max(1) as u32,
                text: text.into(),
                hash: crate::chunk::hash(text),
            }],
        };

        store.write_batch(vec![
            mk("src/pay/refund.rs", "issueRefund", "fn issueRefund(order: Order) {\n    db::mark_refunded(order);\n}"),
            mk("src/pay/charge.rs", "chargeCard", "fn chargeCard(card: Card) {\n    gateway::submit(card);\n}"),
            mk("src/util/log.rs", "logLine", "fn logLine(msg: &str) {\n    println!(\"{}\", msg);\n}"),
        ])?;
        Ok((root, store))
    }

    #[test]
    fn natural_language_query_finds_the_right_function() -> Result<()> {
        let (root, store) = fixture("nl")?;
        let hits = search(&store, "where do we handle a refund", &SearchOptions::default())?;
        assert!(!hits.is_empty());
        assert_eq!(hits[0].hit.path, "src/pay/refund.rs", "got {:?}", hits[0].hit.path);
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn exact_identifier_outranks_everything() -> Result<()> {
        let (root, store) = fixture("ident")?;
        let hits = search(&store, "chargeCard", &SearchOptions::default())?;
        assert_eq!(hits[0].hit.symbol.as_deref(), Some("chargeCard"));
        assert!(hits[0].sources.contains(&"symbol"), "symbol generator should fire");
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn path_filter_scopes_results() -> Result<()> {
        let (root, store) = fixture("pathfilter")?;
        let opts = SearchOptions { path_prefix: Some("src/util".into()), ..Default::default() };
        let hits = search(&store, "refund card log", &opts)?;
        assert!(hits.iter().all(|h| h.hit.path.starts_with("src/util")));
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn packing_respects_the_token_budget() -> Result<()> {
        let (root, store) = fixture("budget")?;
        let hits = search(&store, "refund card log", &SearchOptions::default())?;
        let packed = pack(&store, &root, &hits, 20)?;
        assert!(packed.len() < 20 * BYTES_PER_TOKEN + 200, "budget overrun: {}", packed.len());
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    /// A corpus deep enough to distinguish a 50-candidate pool from a 300-one.
    ///
    /// 55 prose chunks saturate the lexical ranking, pushing the one real
    /// declaration to BM25 rank ~56 — outside a 50-deep pool, inside a 300-deep
    /// one. The declaration then wins on priors, so whether it was *generated*
    /// is observable in the top-1. A smaller fixture cannot detect the bug at
    /// all: with fewer chunks than the pool floor, every pool size sees
    /// everything.
    fn deep_fixture(name: &str) -> Result<(PathBuf, Store)> {
        let root = std::env::temp_dir()
            .join(format!("pudding-search-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let mut store = Store::open(&root)?;

        let mut units = Vec::new();
        for i in 0..55 {
            let text = format!("# guide {i}\n\n{}", "refund client handling. ".repeat(20));
            units.push(FileUnit {
                path: format!("docs/tests/guide-{i:02}.md"),
                hash: crate::chunk::hash(&text),
                lang: None,
                size: text.len() as u64,
                lines: 3,
                preamble: String::new(),
                chunks: vec![Chunk {
                    symbol: None,
                    kind: "text".into(),
                    header: format!("docs/tests/guide-{i:02}.md:1"),
                    start_line: 1,
                    end_line: 3,
                    hash: crate::chunk::hash(&text),
                    text,
                }],
            });
        }

        // Mentions the query terms once — lexically weak, structurally strong.
        let text = "fn processTransaction() {\n    // refund a client\n}".to_string();
        units.push(FileUnit {
            path: "src/pay/handler.rs".into(),
            hash: crate::chunk::hash(&text),
            lang: Some("rust".into()),
            size: text.len() as u64,
            lines: 3,
            preamble: String::new(),
            chunks: vec![Chunk {
                symbol: Some("processTransaction".into()),
                kind: "function_item".into(),
                header: "src/pay/handler.rs > processTransaction".into(),
                start_line: 1,
                end_line: 3,
                hash: crate::chunk::hash(&text),
                text,
            }],
        });

        store.write_batch(units)?;
        Ok((root, store))
    }

    /// Retrieval must not change with the display limit. When the pool was
    /// `(limit * 10).clamp(50, 300)`, asking for more results also widened
    /// candidate generation, so the top of an `-l 40` run did not match the top
    /// of an `-l 2` run — and every benchmark taken at one limit was
    /// unreproducible at the other.
    #[test]
    fn retrieval_does_not_depend_on_the_display_limit() -> Result<()> {
        let (root, store) = deep_fixture("limit_invariance_deep")?;

        let narrow = search(&store, "refund client", &SearchOptions { limit: 2, ..Default::default() })?;
        let wide = search(&store, "refund client", &SearchOptions { limit: 40, ..Default::default() })?;

        // The declaration is only reachable if candidate generation went deep
        // enough. This is the assertion the old pool formula fails.
        assert_eq!(
            narrow.first().map(|s| s.hit.path.as_str()),
            Some("src/pay/handler.rs"),
            "declaration missing from a limit=2 search — candidate pool tracked the display limit"
        );
        let key = |s: &Scored| (s.hit.path.clone(), s.hit.start_line);
        assert_eq!(
            narrow.iter().map(key).collect::<Vec<_>>(),
            wide.iter().take(narrow.len()).map(key).collect::<Vec<_>>(),
            "top-{} differs between limit=2 and limit=40",
            narrow.len()
        );
        for (n, w) in narrow.iter().zip(wide.iter()) {
            assert!(
                (n.score - w.score).abs() < 1e-12,
                "score drift between limits: {} vs {}",
                n.score,
                w.score
            );
        }

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn small_corpus_results_are_limit_stable() -> Result<()> {
        let (root, store) = fixture("limit_invariance")?;
        for query in ["refund card log", "issueRefund", "where do we handle a refund"] {
            let narrow = search(&store, query, &SearchOptions { limit: 2, ..Default::default() })?;
            let wide = search(&store, query, &SearchOptions { limit: 40, ..Default::default() })?;

            let key = |s: &Scored| (s.hit.path.clone(), s.hit.start_line);
            let narrow_keys: Vec<_> = narrow.iter().map(key).collect();
            let wide_prefix: Vec<_> = wide.iter().take(narrow.len()).map(key).collect();
            assert_eq!(
                narrow_keys, wide_prefix,
                "top-{} differs between limit=2 and limit=40 for {query:?}",
                narrow.len()
            );

            // Scores, not just order, must be identical — a wider pool would
            // change RRF ranks and therefore the fused scores.
            for (n, w) in narrow.iter().zip(wide.iter()) {
                assert!(
                    (n.score - w.score).abs() < 1e-12,
                    "score drift for {query:?}: {} vs {}",
                    n.score,
                    w.score
                );
            }
        }
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn adjacent_spans_merge() {
        let mut spans = vec![(10, 20), (22, 30), (80, 90)];
        assert_eq!(merge_spans(&mut spans), vec![(10, 30), (80, 90)]);
    }

    #[test]
    fn stopwords_do_not_become_query_terms() {
        let t = terms_of("how does the auth middleware work");
        assert!(!t.iter().any(|x| x == "how" || x == "the" || x == "does"));
        assert!(t.iter().any(|x| x == "auth"));
    }
}
