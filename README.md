<div align="center">

# 🍮 Pudding Context Engine

### Ask your codebase a question. Get the code back — not a list of filenames.

A local-first code retrieval engine that indexes **any** repository, in **any**
language, and hands your AI assistant the actual source it needs to answer.
One binary. No cloud. No API key. Nothing leaves your machine.

<br>

[![License](https://img.shields.io/github/license/PudinDeveloper/pudding-context-engine?style=for-the-badge&color=1f6feb)](LICENSE)
![Rust](https://img.shields.io/badge/built_with-Rust-000000?style=for-the-badge&logo=rust&logoColor=white)
![Languages](https://img.shields.io/badge/languages-27_+_everything_else-8957e5?style=for-the-badge)
![MCP](https://img.shields.io/badge/speaks-MCP-fd4f00?style=for-the-badge)
![Offline](https://img.shields.io/badge/runs-100%25_offline-2da44e?style=for-the-badge)

[![Stars](https://img.shields.io/github/stars/PudinDeveloper/pudding-context-engine?style=flat-square&color=e3b341)](https://github.com/PudinDeveloper/pudding-context-engine)
[![Issues](https://img.shields.io/github/issues/PudinDeveloper/pudding-context-engine?style=flat-square&color=8957e5)](https://github.com/PudinDeveloper/pudding-context-engine/issues)
[![Last commit](https://img.shields.io/github/last-commit/PudinDeveloper/pudding-context-engine?style=flat-square&color=2da44e)](https://github.com/PudinDeveloper/pudding-context-engine/commits/main)

**[github.com/PudinDeveloper/pudding-context-engine](https://github.com/PudinDeveloper/pudding-context-engine)**

</div>

<br>

<div align="center">

## 🗂️ Speaks your stack

<img src="https://img.shields.io/badge/TIER_1-declaration--level_chunks_·_symbols_·_scope-1f6feb?style=for-the-badge" />

<table>
<tr>
<td align="right" valign="middle" width="200">
<b>⚙️&nbsp;&nbsp;General purpose</b><br>
<sub>19 languages</sub>
</td>
<td valign="middle">

<img src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white" /> <img src="https://img.shields.io/badge/JavaScript-F7DF1E?style=flat-square&logo=javascript&logoColor=black" /> <img src="https://img.shields.io/badge/TypeScript-3178C6?style=flat-square&logo=typescript&logoColor=white" /> <img src="https://img.shields.io/badge/TSX-61DAFB?style=flat-square&logo=react&logoColor=black" /> <img src="https://img.shields.io/badge/Python-3776AB?style=flat-square&logo=python&logoColor=white" /> <img src="https://img.shields.io/badge/Go-00ADD8?style=flat-square&logo=go&logoColor=white" /> <img src="https://img.shields.io/badge/Java-437291?style=flat-square&logo=openjdk&logoColor=white" /> <img src="https://img.shields.io/badge/C-A8B9CC?style=flat-square&logo=c&logoColor=black" /> <img src="https://img.shields.io/badge/C++-00599C?style=flat-square&logo=cplusplus&logoColor=white" /> <img src="https://img.shields.io/badge/Ruby-CC342D?style=flat-square&logo=ruby&logoColor=white" /> <img src="https://img.shields.io/badge/C%23-512BD4?style=flat-square&logo=dotnet&logoColor=white" /> <img src="https://img.shields.io/badge/PHP-777BB4?style=flat-square&logo=php&logoColor=white" /> <img src="https://img.shields.io/badge/Kotlin-7F52FF?style=flat-square&logo=kotlin&logoColor=white" /> <img src="https://img.shields.io/badge/Swift-F05138?style=flat-square&logo=swift&logoColor=white" /> <img src="https://img.shields.io/badge/Scala-DC322F?style=flat-square&logo=scala&logoColor=white" /> <img src="https://img.shields.io/badge/Bash-4EAA25?style=flat-square&logo=gnubash&logoColor=white" /> <img src="https://img.shields.io/badge/Lua-2C2D72?style=flat-square&logo=lua&logoColor=white" /> <img src="https://img.shields.io/badge/Zig-F7A41D?style=flat-square&logo=zig&logoColor=black" /> <img src="https://img.shields.io/badge/Haskell-5D4F85?style=flat-square&logo=haskell&logoColor=white" />

</td>
</tr>
<tr>
<td align="right" valign="middle">
<b>💧&nbsp;&nbsp;BEAM</b><br>
<sub>3 · ExUnit <code>test</code> and<br><code>describe</code> blocks too</sub>
</td>
<td valign="middle">

<img src="https://img.shields.io/badge/Elixir-4B275F?style=flat-square&logo=elixir&logoColor=white" /> <img src="https://img.shields.io/badge/Erlang-A90533?style=flat-square&logo=erlang&logoColor=white" /> <img src="https://img.shields.io/badge/HEEx-FD4F00?style=flat-square&logo=phoenixframework&logoColor=white" />

</td>
</tr>
<tr>
<td align="right" valign="middle">
<b>🗄️&nbsp;&nbsp;Data · config · query</b><br>
<sub>5 · keys, tables and<br>resources become symbols</sub>
</td>
<td valign="middle">

<img src="https://img.shields.io/badge/SQL-4169E1?style=flat-square&logo=postgresql&logoColor=white" /> <img src="https://img.shields.io/badge/JSON-000000?style=flat-square&logo=json&logoColor=white" /> <img src="https://img.shields.io/badge/YAML-CB171E?style=flat-square&logo=yaml&logoColor=white" /> <img src="https://img.shields.io/badge/TOML-9C4121?style=flat-square&logo=toml&logoColor=white" /> <img src="https://img.shields.io/badge/HCL-844FBA?style=flat-square&logo=terraform&logoColor=white" />

</td>
</tr>
</table>

<br>

<img src="https://img.shields.io/badge/TIER_2-overlapping_line_windows_·_fully_searchable-2da44e?style=for-the-badge" />

<table>
<tr><td align="center" width="760">

### 📦 …and every other text file

Makefiles · protobufs · Markdown · Helm charts · `.mdoc` · that in-house DSL half the config lives in

<sub>This is the part most tools skip. **A file is never dropped for the crime of not having a parser.**<br>
On a real 1577-file monorepo, **17%** land in this tier — indexed, ranked and retrievable like everything else.</sub>

</td></tr>
</table>

<sub>Missing yours? Adding a language is a dependency and one match arm — see <a href="AGENTS.md#language-support">AGENTS.md</a>.</sub>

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

### Prerequisites

**Rust 1.88 or newer**, plus a C compiler — the 27 tree-sitter grammars build from C.

| | |
|:--|:--|
| 🦀 **Any OS** *(recommended)* | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| 🪟 **Windows** | `winget install Rustlang.Rustup` — it offers to install the MSVC build tools |
| 🍎 **macOS** | `brew install rust` &nbsp;·&nbsp; then `xcode-select --install` &nbsp;·&nbsp; <sub>see the PATH note below</sub> |
| 🐧 **Linux** | rustup as above &nbsp;·&nbsp; then `build-essential` (Debian) or `gcc` (Fedora/Arch) |
| 🔧 **mise / asdf** | `mise use -g rust@latest` |

<sub>Check with <code>rustc --version</code>. Distro packages (<code>apt</code>, <code>dnf</code>, <code>pacman</code>) often ship a Rust older than 1.88 — rustup or mise avoids that.</sub>

### Build

```bash
git clone https://github.com/PudinDeveloper/pudding-context-engine.git
cd pudding-context-engine
cargo build --release
```

<sub>The first build compiles all 27 grammars, so give it a few minutes; after that it's incremental.</sub>

### Make `pudding` available in any terminal

`cargo build` leaves the binary in `./target/release/`, which is not on your
PATH. Install it properly:

```bash
cargo install --path .
```

That copies it to `~/.cargo/bin/pudding` (`%USERPROFILE%\.cargo\bin` on Windows).
**Open a new terminal**, then confirm:

```bash
pudding --version
```

### "command not found" after installing

This is the common one, and it is not your mistake. `cargo install` always puts
binaries in `~/.cargo/bin`, but only **rustup** adds that folder to your PATH.
If you installed Rust with **Homebrew** (`brew install rust`), with **mise**, or
through a package manager, nothing touched your shell profile — so the binary
exists and your shell cannot see it.

Diagnose it in one line:

```bash
ls -l ~/.cargo/bin/pudding; echo ---; echo $PATH | tr ':' '\n' | grep cargo
```

- File listed, nothing after `---` → PATH problem, fix it below.
- No such file → the build did not install. `cargo build --release` only leaves
  it in `./target/release/`; run `cargo install --path .` from the repo.

Add the folder to your PATH:

| shell | one-off command |
|:--|:--|
| **zsh** (macOS default) | `echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.zshrc` |
| **bash** | `echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.bashrc` |
| **fish** | `fish_add_path ~/.cargo/bin` |
| **PowerShell** | `[Environment]::SetEnvironmentVariable("Path", $env:Path + ";$env:USERPROFILE\.cargo\bin", "User")` |

Then open a new terminal again — PATH changes only apply to shells started
afterwards.

<sub>Prefer not to install it? Every command works with the full path:
<code>./target/release/pudding status</code>. If you do that, use the same full path
in your MCP config.</sub>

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
      "command": "/absolute/path/to/pudding-context-engine/target/release/pudding",
      "args": ["-C", "/absolute/path/to/your/repo", "serve"]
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
| ✅ | `pudding status --json` — machine-readable health, live session tracking |
| 🚧 | Eval harness mined from git history |
| ⬜ | Menubar app + `brew`/`scoop` install |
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

Bugs, language requests and retrieval failures are all welcome on the
[issue tracker](https://github.com/PudinDeveloper/pudding-context-engine/issues).
A query that returns the wrong thing is a genuinely useful report — paste the
query and what you expected.

<br>

## License

[GNU General Public License v3.0](LICENSE). Use it, read it, fork it, ship it —
derivative works stay free too.

<div align="center">
<br>
<sub>Made for the moment your assistant says <i>"let me search the codebase"</i> and you know it's about to spend ten thousand tokens finding out.</sub>
</div>
