<div align="center">

# 🍮 Pudding Context Engine

### Ask your codebase a question. Get the code back — not a list of filenames.

A local-first code retrieval engine that indexes **any** repository, in **any**
language, and hands your AI assistant the actual source it needs to answer.
One binary. No cloud. No API key. Nothing leaves your machine.

<br>

![License](https://img.shields.io/badge/license-GPLv3-1f6feb?style=for-the-badge)
![Rust](https://img.shields.io/badge/built_with-Rust-000000?style=for-the-badge&logo=rust&logoColor=white)
![Languages](https://img.shields.io/badge/languages-27_+_everything_else-8957e5?style=for-the-badge)
![MCP](https://img.shields.io/badge/speaks-MCP-fd4f00?style=for-the-badge)
![Offline](https://img.shields.io/badge/runs-100%25_offline-2da44e?style=for-the-badge)

</div>

<br>

## The problem

Ask an AI assistant *"how does billing work here?"* and watch it work: grep for
`billing`, open six files, grep again, open four more, run out of context, guess.
Every question pays the same tax, and the answer is only as good as the guessing.

Pudding replaces that loop with one call.

<table>
<tr>
<th width="50%">🐌 Without a context engine</th>
<th width="50%">🍮 With Pudding</th>
</tr>
<tr>
<td valign="top">

```
grep -r "billing" .
  → 340 matches
read  billing/index.ts
read  billing/types.ts
grep -r "webhook" billing/
  → 51 matches
read  gateway.service.ts
read  ...
```

*8 round trips. Half the context window.
Still hasn't found the handler.*

</td>
<td valign="top">

```
search_code("billing webhook handler")

→ stripe-webhook-handler.service.ts:34
    StripeWebhookHandlerService
→ lemon-squeezy-...service.ts:30
    BillingProvider

  + the surrounding source
  + each file's imports
  + trimmed to a token budget
```

*One call. 34 ms.*

</td>
</tr>
</table>

<br>

## Get started

```bash
git clone https://github.com/yourname/pudding-context-engine
cd pudding-context-engine
cargo build --release
```

Point it at any repository and index it:

```bash
./target/release/pudding -C ~/code/my-app index
```

```
indexed 1577 file(s) → 13632 chunks  (0 unchanged, 0 removed, 31 skipped)  in 1394ms
```

Then ask it something:

```bash
./target/release/pudding -C ~/code/my-app search "stripe webhook signature verification"
```

```
 1. packages/billing/stripe/src/services/stripe-webhook-handler.service.ts:47-70
    [or+symbol~+symbol~] rrf=0.0700 bm25=-22.28
    ...stripe-webhook-handler.service.ts > StripeWebhookHandlerService > verifyWebhookSignature
 2. packages/billing/lemon-squeezy/src/services/lemon-squeezy-webhook-handler.service.ts:57-96
    [or+symbol~+symbol~] rrf=0.0474 bm25=-15.03
    ...lemon-squeezy-webhook-handler.service.ts > LemonSqueezyWebhookHandlerService > verifyWebhookSignature
```

<sub>Real output. It shows which generators voted and why — retrieval you can audit, not a black box.</sub>

Add `--context` and it prints the assembled source, imports included, trimmed to
a token budget — ready to paste into any model.

<br>

## Plug it into Claude Code

Pudding speaks **MCP** over stdio, so your assistant can call it directly:

```json
{
  "mcpServers": {
    "pudding": {
      "command": "/path/to/pudding",
      "args": ["-C", "/path/to/your/repo", "serve"]
    }
  }
}
```

Four tools, deliberately few — a retrieval server with ten knobs just invites the
model to grep in a loop again:

| tool | what it does |
|:--|:--|
| 🔍 `search_code` | question in, assembled source spans out |
| 📄 `read_span` | exact line range of a file |
| 📊 `index_status` | freshness and coverage by language |
| ♻️ `reindex` | catch up with the working tree |

<br>

## Languages

**27 languages get syntax-aware treatment** — split at real declaration
boundaries, with symbol names and enclosing scope attached.

<div align="center">

<sub>**General purpose**</sub><br>
<img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white" />
<img src="https://img.shields.io/badge/JavaScript-F7DF1E?style=flat-square&logo=javascript&logoColor=black" />
<img src="https://img.shields.io/badge/TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white" />
<img src="https://img.shields.io/badge/TSX-61DAFB?style=flat-square&logo=react&logoColor=black" />
<img src="https://img.shields.io/badge/Python-3776AB?style=flat-square&logo=python&logoColor=white" />
<img src="https://img.shields.io/badge/Go-00ADD8?style=flat-square&logo=go&logoColor=white" />
<img src="https://img.shields.io/badge/Java-437291?style=flat-square&logo=openjdk&logoColor=white" />
<img src="https://img.shields.io/badge/C-A8B9CC?style=flat-square&logo=c&logoColor=black" />
<img src="https://img.shields.io/badge/C++-00599C?style=flat-square&logo=cplusplus&logoColor=white" />
<img src="https://img.shields.io/badge/Ruby-CC342D?style=flat-square&logo=ruby&logoColor=white" />
<img src="https://img.shields.io/badge/C%23-512BD4?style=flat-square&logo=dotnet&logoColor=white" />
<img src="https://img.shields.io/badge/PHP-777BB4?style=flat-square&logo=php&logoColor=white" />
<img src="https://img.shields.io/badge/Kotlin-7F52FF?style=flat-square&logo=kotlin&logoColor=white" />
<img src="https://img.shields.io/badge/Swift-F05138?style=flat-square&logo=swift&logoColor=white" />
<img src="https://img.shields.io/badge/Scala-DC322F?style=flat-square&logo=scala&logoColor=white" />
<img src="https://img.shields.io/badge/Bash-4EAA25?style=flat-square&logo=gnubash&logoColor=white" />
<img src="https://img.shields.io/badge/Lua-2C2D72?style=flat-square&logo=lua&logoColor=white" />
<img src="https://img.shields.io/badge/Zig-F7A41D?style=flat-square&logo=zig&logoColor=black" />
<img src="https://img.shields.io/badge/Haskell-5D4F85?style=flat-square&logo=haskell&logoColor=white" />

<br><br>

<sub>**BEAM** — with Elixir's `call`-based grammar handled properly, ExUnit `test` and `describe` blocks included</sub><br>
<img src="https://img.shields.io/badge/Elixir-4B275F?style=flat-square&logo=elixir&logoColor=white" />
<img src="https://img.shields.io/badge/Erlang-A90533?style=flat-square&logo=erlang&logoColor=white" />
<img src="https://img.shields.io/badge/HEEx-FD4F00?style=flat-square&logo=phoenixframework&logoColor=white" />

<br><br>

<sub>**Data · config · query** — keys, tables and resource names become searchable symbols</sub><br>
<img src="https://img.shields.io/badge/SQL-4169E1?style=flat-square&logo=postgresql&logoColor=white" />
<img src="https://img.shields.io/badge/JSON-000000?style=flat-square&logo=json&logoColor=white" />
<img src="https://img.shields.io/badge/YAML-CB171E?style=flat-square&logo=yaml&logoColor=white" />
<img src="https://img.shields.io/badge/TOML-9C4121?style=flat-square&logo=toml&logoColor=white" />
<img src="https://img.shields.io/badge/HCL-844FBA?style=flat-square&logo=terraform&logoColor=white" />

</div>

<br>

### 📦 …and every other text file, too

This is the part most tools skip. Your Makefiles, your protobufs, your `.mdoc`
docs, your Helm charts, that in-house DSL half the config lives in — all of it
gets indexed with overlapping line windows and stays fully searchable.

A file is never skipped for the crime of not having a parser. On a real
1577-file monorepo, **17% of files** land in this tier and remain retrievable.

<br>

## Why it holds up

<table>
<tr><td width="33%" valign="top">

### ⚡ Instant
**1.39 s** to index 1577 files.
**26 ms** to re-scan when nothing
changed. **52 ms** for a one-file
edit. Fast enough to run on save.

</td><td width="33%" valign="top">

### 🧠 Content-addressed
`touch` costs nothing. A formatter
that rewrites identical bytes costs
nothing. Switching branches only
re-indexes what genuinely differs.

</td><td width="33%" valign="top">

### 🔒 Yours
Everything stays on disk in a single
SQLite file at `.pudding/`. No
network calls, no telemetry, no
account. Works on a plane.

</td></tr>
<tr><td valign="top">

### 🎯 Built for code
Lexical search that knows
`handleCheckout` contains "checkout",
that a declaration beats a doc
paragraph, and that a path like
`supabase/clients/` is evidence.

</td><td valign="top">

### 🧩 Answers, not hits
Adjacent matches merge into one span.
Each file's imports ride along once.
Output is trimmed to a token budget
so it fits the window you have.

</td><td valign="top">

### 🪶 One binary
No Docker, no Postgres, no vector
database, no embedding service, no
background daemon. Build it, point it
at a repo, done.

</td></tr>
</table>

<br>

## Honest about what it isn't

This is a young project, and it would rather tell you the truth than oversell.

- **Retrieval is lexical today.** BM25 with symbol matching and structural
  priors — no embeddings yet. It is genuinely strong on identifiers, paths and
  error strings, and it can miss when your wording shares no vocabulary with the
  code *and* the words you chose are common ones.
- **On a four-query benchmark it lands three.** The fourth misses, and the
  cause is [documented in detail](AGENTS.md#the-known-miss--and-a-retracted-explanation)
  — including the earlier explanation for it that turned out to be wrong.
- **There is no proper evaluation yet.** Four hand-picked queries is not a
  benchmark, and the [next thing being built](AGENTS.md#next-the-eval-harness)
  mines ground truth from the repo's own git history so every future change is
  justified by a number.
- **The binary is 44 MB.** Twenty-seven compiled tree-sitter grammars.

<br>

## Roadmap

| | |
|:--|:--|
| ✅ | Incremental indexing, 27 languages + universal fallback |
| ✅ | Hybrid lexical retrieval, span assembly, MCP server |
| 🚧 | Eval harness mined from git history |
| ⬜ | Embeddings + HNSW for the vocabulary-gap cases |
| ⬜ | Cross-encoder reranking |
| ⬜ | Cross-file symbol graph — callers, callees, blast radius |
| ⬜ | File watcher for index-on-save |

<br>

## Contributing

Adding a language is usually a Cargo dependency and one match arm in
`src/lang.rs`. Two rules, both learned painfully and both written up in
[AGENTS.md](AGENTS.md): read node names off the real grammar instead of guessing
them, and never trust a measurement you have not tried to break.

Engineering documentation lives entirely in **[AGENTS.md](AGENTS.md)** —
architecture, rationale, benchmarks, and a methodology section recording the
specific ways measurements here have gone wrong before.

<br>

## License

GNU General Public License v3.0. Use it, read it, fork it, ship it — derivative
works stay free too.

<div align="center">
<br>
<sub>Made for the moment your assistant says <i>"let me search the codebase"</i> and you know it's about to spend ten thousand tokens finding out.</sub>
</div>
