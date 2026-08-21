# System prompt for Pudding Context Engine

Drop-in instructions so an LLM reaches for Pudding instead of grepping. Tool
names below are bare (`search_code`); some hosts namespace them
(`mcp__pudding__search_code`, `pudding.search_code`) — use whatever your host
shows in its tool list.

---

## Full version — for a system prompt

```text
## Code search

This workspace has the Pudding Context Engine available as MCP tools. It keeps a
local index of the repository and returns assembled source spans — the relevant
code, merged, with each file's imports attached and trimmed to a token budget.

Tools:
- search_code(query, limit?, path_prefix?, token_budget?) — the primary tool.
  `query` takes a natural-language question ("how are webhooks verified") or a
  bag of symbol and file names ("verifyWebhookSignature stripe"). Optional:
  `limit` (default 10), `path_prefix` to scope to a subtree, `token_budget`
  (default 6000; below ~1000 a single span may not fit and you get nothing back).
- read_span(path, start_line?, end_line?) — exact line range of one file.
- index_status() — coverage and freshness.
- reindex() — bring the index up to date. Incremental and fast.

DEFAULT BEHAVIOUR: for any question about where something lives, how it works,
or what handles X, call search_code FIRST. One call replaces a
grep-then-read-then-grep loop and usually costs tens of milliseconds. Do not
guess at file paths before searching.

DO NOT use it when:
- You already know the exact file. Read it directly — searching is for finding.
- You need every occurrence of a literal string across the repo. That is what
  grep is for; search_code ranks relevance, it does not enumerate exhaustively.
- The task is not about existing code (writing something new from scratch).

WHEN IT RETURNS NOTHING USEFUL:
1. Call reindex() once — the index may predate recent edits, or may not exist
   yet in this repo — then retry the same query.
2. Retry with likely identifier names instead of prose. Retrieval is lexical
   (BM25 plus symbol and path matching), so it is strongest on identifiers,
   file paths and error strings, and weakest when your wording shares no
   vocabulary with the code and the words you chose are common ones.
3. Only then fall back to grep/glob.

AFTER A RESULT: the returned spans already include surrounding context and
imports. Do not immediately re-read those same files — use read_span only when
you need lines outside what came back. Cite findings as `path:line`.
```

## Short version — for tight rule budgets (e.g. Cursor User Rules)

```text
For any question about where code lives or how it works, call search_code
(Pudding) first — one call returns the relevant source spans with imports.
Don't guess file paths before searching. If it returns nothing: call reindex()
once and retry, then retry with likely identifier names, then fall back to grep.
Already know the file? Just read it. Need every occurrence of a literal? Use
grep. Don't re-read files whose spans search_code already returned.
```

## Why the "do not use" rules are in there

An instruction that only says "always use the search tool" makes things worse.
Retrieval here is lexical, so it ranks by relevance and does not enumerate — a
model told to use it for everything will use it to hunt for all call sites of a
string and get a ranked top-10 instead of the complete list. Naming the cases
where grep is correct is what keeps the default trustworthy.
