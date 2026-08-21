#!/usr/bin/env bash
# Pudding Context Engine — one-shot setup for macOS / Linux.
#
# Puts `pudding` on your PATH and registers it with the AI coding tools you
# actually have installed. Safe to re-run: every step checks before it writes,
# and nothing is overwritten.
#
#   bash scripts/setup.sh
set -uo pipefail

BIN="$HOME/.cargo/bin/pudding"
ok()   { printf '  \033[32m✓\033[0m %s\n' "$1"; }
skip() { printf '  \033[90m·\033[0m %s\n' "$1"; }
warn() { printf '  \033[33m!\033[0m %s\n' "$1"; }
die()  { printf '  \033[31m✗\033[0m %s\n' "$1"; exit 1; }

echo "Pudding Context Engine — setup"
echo

# ---------------------------------------------------------------- preflight
command -v python3 >/dev/null 2>&1 || die "python3 not found (needed to edit JSON configs safely)"

if [ ! -x "$BIN" ]; then
  echo "The binary is not installed at $BIN"
  if [ -x "./target/release/pudding" ]; then
    die "found ./target/release/pudding — run 'cargo install --path .' first"
  fi
  die "run 'cargo install --path .' from the repo, then re-run this script"
fi
ok "binary: $BIN ($("$BIN" --version))"

# ------------------------------------------------------------------ 1. PATH
# cargo always installs here, but only rustup adds it to your shell profile.
case ":$PATH:" in
  *":$HOME/.cargo/bin:"*) skip "~/.cargo/bin already on PATH" ;;
  *)
    for rc in "$HOME/.zshrc" "$HOME/.bashrc"; do
      [ -e "$rc" ] || [ "$rc" = "$HOME/.zshrc" ] || continue
      if grep -q '\.cargo/bin' "$rc" 2>/dev/null; then
        skip "$(basename "$rc") already mentions ~/.cargo/bin"
      else
        printf '\n# Added by Pudding Context Engine setup\nexport PATH="$HOME/.cargo/bin:$PATH"\n' >> "$rc"
        ok "added ~/.cargo/bin to $(basename "$rc")"
      fi
    done
    warn "open a NEW terminal for the PATH change to take effect"
    ;;
esac

# ---------------------------------------------------- 2. MCP host registration
register_json() {  # $1 = config path, $2 = human label, $3 = create-if-missing
  python3 - "$1" "$2" "$3" "$BIN" <<'PY'
import json, os, stat, sys
path, label, create, binary = sys.argv[1], sys.argv[2], sys.argv[3] == "yes", sys.argv[4]
path = os.path.expanduser(path)

if not os.path.exists(path):
    if not create:
        print(f"  \033[90m·\033[0m {label} not installed (no {path})"); sys.exit(0)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data, mode = {}, 0o600
else:
    mode = stat.S_IMODE(os.stat(path).st_mode)
    try:
        with open(path) as f:
            raw = f.read().strip()
        # A 0-byte config is not corrupt — VS Code ships one. Treat it as empty.
        data = (json.loads(raw) if raw else {}) or {}
    except Exception as e:
        print(f"  \033[33m!\033[0m {label}: could not parse {path} ({e}) — left untouched"); sys.exit(0)

servers = data.setdefault("mcpServers", {})
if servers.get("pudding", {}).get("command") == binary:
    print(f"  \033[90m·\033[0m {label} already registered"); sys.exit(0)

# Back up before the first modification only.
bak = path + ".bak-pudding"
if os.path.exists(path) and not os.path.exists(bak):
    import shutil; shutil.copy2(path, bak)

servers["pudding"] = {"command": binary, "args": ["serve"]}
tmp = path + ".tmp"
with open(tmp, "w") as f:
    json.dump(data, f, indent=2); f.write("\n")
os.chmod(tmp, mode)
os.replace(tmp, path)
print(f"  \033[32m✓\033[0m {label} registered ({path})")
PY
}

echo
echo "Registering with MCP hosts:"

# Claude Code — prefer its own CLI, which owns the file format.
if command -v claude >/dev/null 2>&1; then
  if python3 -c "
import json,os,sys
p=os.path.expanduser('~/.claude.json')
d=json.load(open(p)) if os.path.exists(p) else {}
sys.exit(0 if 'pudding' in (d.get('mcpServers') or {}) else 1)" 2>/dev/null; then
    skip "Claude Code already registered"
  else
    claude mcp add --scope user pudding -- "$BIN" serve >/dev/null 2>&1 \
      && ok "Claude Code registered (via claude mcp add)" \
      || warn "claude mcp add failed — register manually"
  fi
else
  skip "Claude Code CLI not found"
fi

register_json "$HOME/.cursor/mcp.json"                                    "Cursor"         yes
register_json "$HOME/Library/Application Support/Claude/claude_desktop_config.json" "Claude Desktop" no
register_json "$HOME/Library/Application Support/Code/User/mcp.json"      "VS Code"        no

# ------------------------------------------------- 3. Prefer-pudding instruction
CLAUDE_MD="$HOME/.claude/CLAUDE.md"
echo
if [ -f "$CLAUDE_MD" ] && grep -q "pudding" "$CLAUDE_MD" 2>/dev/null; then
  skip "~/.claude/CLAUDE.md already mentions pudding"
else
  mkdir -p "$(dirname "$CLAUDE_MD")"
  cat >> "$CLAUDE_MD" <<'MD'

<!-- pudding-context-engine:begin -->
# Code search

Pudding Context Engine is available as the `pudding` MCP server in every repo.

**Default to `mcp__pudding__search_code` for any question about where something
lives or how it works.** One call returns the relevant source spans with imports
attached, already merged and trimmed to a token budget.

- Already know the exact file? Just `Read` it. Searching is for finding.
- Empty result? Call `mcp__pudding__reindex` once, then retry.
- Still nothing? Retrieval is lexical, so retry with likely identifier names
  before falling back to `Grep`/`Glob`.
- Need every occurrence of a literal string? Use `Grep` — search_code ranks
  relevance, it does not enumerate.
<!-- pudding-context-engine:end -->
MD
  ok "appended the prefer-pudding instruction to ~/.claude/CLAUDE.md"
fi

# ------------------------------------------------------------------- 4. verify
echo
echo "Verifying:"
if printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
   | "$BIN" serve 2>/dev/null | grep -q '"serverInfo"'; then
  ok "MCP server responds to a handshake"
else
  warn "the MCP handshake did not respond as expected"
fi

echo
echo "Done. Restart Claude Code / Cursor to pick up the new server."
echo "Then, in any repo:  pudding status"
