# AGENTS.md

Technical reference for [Pudding Context Engine](https://github.com/PudinDeveloper/pudding-context-engine). This is the canonical
engineering document — `CLAUDE.md` points here, and `README.md` is the
user-facing page. Everything about how and why the engine works belongs in this
file.

## Build and test

```bash
cargo build --release      # 27 compiled grammars; a clean build is slow
cargo test                 # 48 tests, all fast
cargo run -- -C /path/to/repo index
```

Requires **Rust 1.88+** (`rust-version` in `Cargo.toml`; the binding constraint
is the `ignore` crate) and a C compiler for the grammars.

Rust is installed via `mise` on this machine. If `cargo` is not on PATH:
`export PATH="$HOME/.local/share/mise/shims:$PATH"`.

## Architecture

```
┌─ Sync ──────────────────────────────────────────────────┐
│  ignore-crate walk (.gitignore aware) → blake3 per file  │
│  size+mtime fast path, content-hash write gate           │
└───────────────────┬──────────────────────────────────────┘
┌─ Parse ───────────▼──────────────────────────────────────┐
│  tier 1  tree-sitter, 27 grammars → declaration chunks   │
│  tier 2  40-line windows, 10 overlap → literally anything│
│  tier 3  SCIP/LSP xrefs  (not built)                     │
└───────────────────┬──────────────────────────────────────┘
      ┌─────────────┼──────────────┬───────────────┐
   ┌──▼───┐   ┌─────▼─────┐  ┌─────▼─────┐  ┌──────▼─────┐
   │ BM25 │   │  vector   │  │  symbol   │  │  signals   │
   │ FTS5 │   │ (not built)│ │  exact +  │  │ path, kind,│
   │      │   │           │  │  fuzzy    │  │ prose/test │
   └──┬───┘   └─────┬─────┘  └─────┬─────┘  └──────┬─────┘
      └─────────────┴──────┬───────┴───────────────┘
┌────────────────────────▼─────────────────────────────────┐
│  weighted RRF → structural priors → span merge → pack    │
│  cross-encoder rerank  (not built)                       │
└────────────────────────┬─────────────────────────────────┘
                    MCP over stdio
```

### Layout

```
src/lang.rs     grammar registry: extension → language, chunk kinds, symbol extraction
src/chunk.rs    two-tier chunking, container descent, headers, preamble extraction
src/store.rs    SQLite schema, FTS5, sub-token splitting, candidate SQL
src/index.rs    walk, filter, hash, parallel parse, batched write
src/search.rs   generators, weighted RRF, priors, span merge, packing
src/mcp.rs      JSON-RPC over stdio
src/status.rs   the status payload: closed vocabularies, server-side headline
src/session.rs  session liveness by advisory file lock
src/registry.rs cross-repo registry of known repositories
src/paths.rs    platform state dir, RFC 3339 formatting
```

## The status contract

`pudding status --json [--all]` emits the payload the menubar app renders. Two
rules govern it, and both exist to stop the UI from claiming more than we know:

- **Closed vocabularies.** `repos[].state` is one of `fresh | stale | unknown |
  missing | unreadable`; `watcher.state` is `absent | stopped | running |
  degraded`. `unreadable` is deliberately distinct from a zero chunk count — an
  index we could not open must never render as an empty one.
- **The headline is computed in the CLI**, not the frontend, so the two surfaces
  can never disagree about what is true. It says "Pudding is ready", never
  "running", because until a watcher exists nothing of ours runs continuously.

Sections we cannot yet determine honestly are `null` rather than a plausible
default: `registration` and `autostart` arrive with their own phases, and an
empty array would assert "registered nowhere", which is a different claim.

### Session liveness is an advisory lock, not a process scan

`serve` holds an exclusive `File::lock` on `<state>/sessions/<pid>.lock` for its
lifetime. The kernel releases it when the process dies — including under
`SIGKILL`, which is how MCP hosts terminate children — so liveness needs no
heartbeat and has no staleness window. A lock we can acquire is one nobody
holds, so the reader reaps it. Metadata lives in an unlocked sibling `.json`
because an exclusive lock on Windows denies readers.

Rejected: scanning the process table. A name match cannot attribute a session to
a repository, matches any binary called `pudding`, and truncates at 15 characters
on Linux. This is also why `rust-version` is **1.89** — `File::lock` stabilised
there (verified against the stdlib docs, not assumed).

### Reading another repo's index

`Store::open_reader` does not create the directory and does not apply the schema:
it opens somebody else's database and must not migrate it. It opens read-write
rather than `SQLITE_OPEN_READ_ONLY` on purpose — a database with an
uncheckpointed WAL needs write access to recover it. Measured on this repo:
`index.db` at 4096 bytes beside a 749,872-byte `-wal` reads correctly as 12
files / 236 chunks. `immutable=1` would have reported zero, which is worse than
failing. `busy_timeout` is set explicitly because rusqlite's 5000 ms default is
documented as subject to change, and a status panel must not stall for five
seconds behind an indexer.

### `serve` refreshes on startup

This is why no daemon is needed for freshness: the only moment the index must be
current is when an assistant starts asking, and that is exactly session start.
Verified end to end — append a function, `status` reports `stale`, open a session,
`search_code` finds it with no manual reindex, `status` reports `fresh`.
Diagnostics go to **stderr**; stdout is the JSON-RPC channel and a stray byte
there corrupts the protocol. Skipped above `AUTO_REFRESH_FILE_LIMIT` indexed
files, since the walk is O(files) and a very large monorepo would show up as the
assistant being slow to wake.

## Design rationale

**Two-tier chunking is what makes it repo-agnostic.** Every design that indexes
only the languages it has a parser for silently drops your Terraform, your
protobufs, your Makefiles, and the in-house DSL that half the config lives in.
A file with no grammar still gets window-chunked and is still retrievable. On
the test repo, 267 of 1577 files (17%) fall through to tier 2 — almost all
Markdown.

**Chunks carry a synthetic header.** `path > class > method` is stored alongside
the body. A bare function body is nearly context-free to a retriever; the
enclosing path is most of what makes it identifiable.

**Imports are stored once per file, not per chunk.** Gluing the import block
onto every chunk makes every chunk in a file look alike to BM25 — and would do
the same to an embedder. They are re-attached at pack time, where they are
actually useful.

**Content-addressed change detection.** A file is re-read only if size or mtime
moved, and re-written only if its content hash changed. `touch` costs nothing, a
formatter that produces identical bytes costs nothing, and a branch switch costs
only what genuinely differs. The same property is what will let embeddings —
keyed on `chunks.hash` — survive edits that don't touch them.

**Weighted RRF, not score blending.** BM25 scores and cosine similarities are
not on comparable scales, and normalising them is a per-corpus tuning job. Rank
fusion needs none, and it is the seam the vector generator and the reranker drop
into without touching anything upstream.

**Term specificity gates the symbol generators.** An exact symbol match on
`webhook` is strong evidence; the same match on `setup` is nearly none. Each
(term, generator) pair is weighted by `1/(1 + df/12)` — saturating IDF, which
separates a 5-symbol term from a 60-symbol term far harder than `ln(N/df)` does
at code scale.

**Candidate pool depth is independent of the display limit.** `CANDIDATE_POOL`
is a constant. See the methodology note below for why this is load-bearing.

## Language support

Tier 1 is 27 languages. Tier 2 is every other text file: 40-line windows with
10 of overlap — fully indexed, retrievable and rankable, but without symbols,
which excludes those chunks from two of the four retrieval generators and from
the declaration prior. Promoting a format to tier 1 mostly buys *symbols* — key
paths, table names, resource names — not better chunk boundaries.

Adding a language is a Cargo dependency plus a match arm in `lang.rs`. Two
constraints, both learned the hard way:

- **tree-sitter must stay ≥ 0.26.** Seven grammars (HCL, C#, PHP, Swift, Scala,
  Bash, Lua) ship a parser ABI that 0.24 rejects — and it fails at
  `set_language()`, at runtime, not at build time. `every_language_loads` is the
  test that pins this. Do not downgrade tree-sitter.
- **Read node names off the grammar; never assume them.** PHP names declarations
  with `name`, Bash with `word`, Erlang with `atom`, TOML with `bare_key`. Swift
  reports `struct` *and* `extension` as `class_declaration`. Elixir has no `def`
  node at all — every form is a `call` whose first child is an `identifier`,
  which is why `is_chunk_node` is predicate-based for Elixir. A wrong guess does
  not fail loudly; it yields `symbol = NULL` silently.

To probe a grammar before wiring it up, build a scratch crate that parses a
sample and prints node kinds two or three levels deep. That is how every node
name in `lang.rs` was established.

Three grammars needed community forks, because the canonical crates are pinned
to a tree-sitter old enough to be unusable: SQL uses `tree-sitter-sequel`, TOML
`tree-sitter-toml-ng`, Kotlin `tree-sitter-kotlin-ng`. Dockerfile and Vue have
no maintained fork and remain tier 2.

### Containers descend, and one-line headers are suppressed

A declaration containing other declarations always descends: members become
chunks, and the container contributes a short header chunk covering its
docstring and imports. Emitting the outermost declaration that merely *fits* in
`MAX_CHUNK_BYTES` loses everything inside it — which for Elixir was close to
total, since idiomatic modules sit well under the limit. Before this rule, a
realistic five-module Elixir project produced three symbols (the module names);
after, it produces nineteen, including every function and every ExUnit
description.

The header chunk is suppressed when it would be a single line. BM25 rewards
short documents, so a bare `export class Foo {` is bait: it outranks the method
that answers the question. Measured on the 1577-file repo, emitting one-line
headers pushed two benchmark queries out of rank 1. Compact containers stay
reachable through the scope tokens folded into their members in `store.rs`.

## Status

Phase 1 is built and working. 48 tests pass.

| | |
|---|---|
| ✅ Walk, filter, content-hash change detection | `src/index.rs` |
| ✅ tree-sitter chunking, 27 languages + universal fallback | `src/chunk.rs`, `src/lang.rs` |
| ✅ SQLite + FTS5, camel/snake sub-token indexing | `src/store.rs` |
| ✅ 4-generator retrieval, weighted RRF, priors, span packing | `src/search.rs` |
| ✅ MCP server, 4 tools | `src/mcp.rs` |
| ✅ Status contract, session locks, self-freshening `serve` | `src/status.rs`, `src/session.rs` |
| ⬜ Git-history eval harness | **next** |
| ⬜ Embeddings + HNSW | |
| ⬜ Cross-encoder reranker | |
| ⬜ Symbol graph + expansion | |
| ⬜ File watcher (`index_paths` is the entry point) | |

### Measured, on a 1577-file TypeScript monorepo

| | |
|---|---|
| Cold index | 1577 files → 13,632 chunks in **1.39 s** |
| No-op rescan | **26 ms** |
| One-file edit | **52 ms** |
| `touch`, no content change | 0 files written |
| Index size | 7.4 MB of source |
| Symbol coverage | 43% of chunks named (SQL went 0 → 889) |
| Binary | 44 MB — 27 compiled grammars dominate it |

Benchmark queries, measured at `-l 10`:

| query | wanted | rank |
|---|---|---|
| `billing webhook handler` | `stripe-webhook-handler.service.ts` | 1 |
| `stripe webhook signature verification` | `verifyWebhookSignature` | 1 |
| `where are database migrations defined` | `tools/migrations.ts` | 2 |
| `supabase client setup` | `packages/supabase/src/clients/` | not in top 10 |

## The known miss — and a retracted explanation

The word "setup" appears in zero of the five files under
`packages/supabase/src/clients/` (they all say `create`). That much is measured
and holds up.

**The conclusion originally drawn from it was wrong.** It was written up as a
semantic gap and as the argument for embeddings. Adversarial verification broke
that. The control nobody ran first: paraphrase the query, on the unmodified
binary.

| query | df of 3rd term | result |
|---|---|---|
| `supabase client initialisation` | 0 | ranks 2, 3, 5 |
| `supabase client bootstrap` | 9 | ranks 2, 3 |
| `supabase client configure` | 204 | miss |
| `supabase client setup` | 272 | miss |
| `supabase client configuration` | 405 | miss |

Every one of those words is equally absent from the five files, so the
vocabulary gap is identical in every row. Success tracks the third term's corpus
frequency, not its distance from `createBrowserClient`. It is distractor
interference, not meaning.

The real defect was candidate *generation*, not ranking: at the default limit
those chunks were never proposed, so no prior could reach them — "unfixable by
priors" was true and irrelevant. `search_symbol_like`'s
`ORDER BY LENGTH(symbol) LIMIT 8` is the direct cause, and it is anti-correlated
with relevance: `getSupabaseBrowserClient` is long precisely because it carries
more of the query's vocabulary.

Adding a `cover` generator — declarations whose name contains ≥2 distinct query
terms — takes this query from rank 32 to rank 2 with no regressions, no
embeddings, no reindex, +3 ms. Validated in a scratch build; **not yet applied
here.**

Embeddings may still earn their place. This query is not the evidence for them.

## Methodology notes

These are the traps this codebase has actually fallen into. Read them before
producing any measurement.

**Measure at `-l 10`.** `pool` used to be `(limit * 10).clamp(50, 300)`, which
tied candidate generation to a display parameter: `-l 40` silently tripled the
pool relative to the `-l 10` the CLI and MCP server use. It flipped a verdict —
a candidate fix looked clean at `-l 40` and did nothing at `-l 10`. Fixed by
`CANDIDATE_POOL`, and pinned by `retrieval_does_not_depend_on_the_display_limit`.

**A regression test that cannot fail is worse than none.** The first version of
that test used a 3-chunk fixture — fewer chunks than the old pool floor of 50 —
so it passed with the bug reintroduced. Always confirm a new regression test
fails on the bug before trusting it.

**Parse the tool's real output.** One measurement harness grepped only the path
line of each result while searching for a symbol name, and reported a rank-1 hit
as "not in top 10". Results print across two lines.

**Four hand-picked queries is not an evaluation.** Adding priors fixed two
queries and broke a third, caught only by eyeballing results one at a time. The
ground truth for the failing query was asserted rather than established, and was
itself partly wrong — the repo's own canonical answer lives in
`docs/data-fetching/supabase-clients.mdoc` and `packages/supabase/AGENTS.md`,
neither of which the assumed ground truth included. Grading an engine against an
unverified target produces confident, wrong conclusions.

**A test that reads machine-wide state is measuring the machine.**
`a_held_lock_reads_as_live_and_a_dropped_one_is_reaped` asserted
`live().len() == before + 1` against the shared sessions directory — which holds
a lock for every `pudding serve` on the box. Editors start and stop those on
their own schedule, so the count moved underneath the test: 2 failures in 5 runs
while an MCP host was restarting servers, 0 in 10 with nothing churning. Running
the test alone did not clear it, which is what ruled out the obvious suspicion
that the two `session` tests were racing each other. Reproducing it on demand
took a helper that added and released held locks in that directory: 3 failures
in 10 runs, then 0 in 20 after the fix. `session` and `registry` now take the
directory as a parameter, and their tests pass one of their own — the registry
test had also been writing to the user's real `registry.json`.

**Separate what was measured from what was inferred**, in writing, every time.

## Next: the eval harness

Mine ground truth from the repo's own git history — each commit message is a
query, the files it touched are the relevant set. A few thousand commits gives a
free, repo-specific benchmark with no labelling. Track recall@10 and MRR, then
run it across a spread of repos and watch which language falls over. Every
change after this point — chunk geometry, fusion weights, priors, the reranker —
gets justified by a number rather than by four queries and a hunch.
