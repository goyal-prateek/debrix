# IDE MCP Setup (Phase 2)

Debrix exposes a **local Streamable HTTP MCP** server while the desktop app is running:

| Service | Address |
| ------- | ------- |
| OTLP ingest | `http://127.0.0.1:17418` |
| MCP | `http://127.0.0.1:17419/mcp` |

Canonical defaults: [`packages/ports.json`](../packages/ports.json). If Debrix shows different ports (busy port / user override), use the URLs from the app’s **IDE** panel.

Prerequisite: **Debrix desktop must be open**.

Shared plugin package (Cursor + Claude Code + Codex) — skills live only here:

- Working copy: `apps/ide-plugin/`
- Public repo (Cursor Marketplace URL): [goyal-prateek/debrix-plugin](https://github.com/goyal-prateek/debrix-plugin)
- Sync: `./scripts/publish-plugin.sh sync`

```text
apps/ide-plugin/
└── skills/
    ├── debrix-debug/SKILL.md       # inspect local traces via MCP
    └── debrix-instrument/SKILL.md  # pip install + SDK instrumentation
```

---

## Install paths

### 1. One-click Cursor MCP (tools only)

Start Debrix desktop first, then click:

[![Add Debrix MCP to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9)

Raw deeplink:

```text
cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9
```

Or Debrix → **IDE** (⌘3) → **Add to Cursor**.

### 2. Cursor plugin (MCP + skill)

```bash
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/apps/ide-plugin" ~/.cursor/plugins/local/debrix
# Reload Window in Cursor
```

### 3. Claude Code plugin

```text
/plugin marketplace add ./apps/ide-plugin
/plugin install debrix@debrix-plugins
```

CLI:

```bash
claude plugin marketplace add ./apps/ide-plugin
claude plugin install debrix@debrix-plugins
```

### 4. Codex plugin

Repo-local marketplace: [`.agents/plugins/marketplace.json`](../.agents/plugins/marketplace.json) → `./apps/ide-plugin`.

1. Open this repo in Codex / ChatGPT Work mode
2. **Plugins** → install **Debrix** from the local marketplace
3. Restart Codex if it does not appear after the first clone

CLI (when available):

```bash
codex plugin marketplace add ./
# then install debrix from Plugins
```

### 5. Manual MCP config (any host)

```json
{
  "mcpServers": {
    "debrix": {
      "url": "http://127.0.0.1:17419/mcp"
    }
  }
}
```

Claude / Codex often prefer `"type": "http"` alongside `url` (see `apps/ide-plugin/.mcp.json`).

### 6. Portable skills only (fallback)

```bash
cp -R apps/ide-plugin/skills/debrix-debug ~/.claude/skills/debrix-debug
cp -R apps/ide-plugin/skills/debrix-instrument ~/.claude/skills/debrix-instrument
# Codex: drop the same SKILL.md dirs into the host skills path
```

---

## Tools

| Tool | Purpose |
| ---- | ------- |
| `list_traces` | Filter by agent, status, time |
| `get_trace` | Full span tree |
| `get_latest_failed_trace` | Latest ERROR / manually marked failure |
| `find_spans` | Span name / kind / error search |
| `get_span_messages` | Conversation payloads |
| `get_trace_link` | Select trace in Debrix UI; returns `debrix://trace/<id>` deep link |
| `query_schema` | SQLite handbook (call before SQL) |
| `query` | Read-only SELECT |

## Quick demo

```bash
# terminal 1
cd apps/desktop && pnpm tauri dev

# terminal 2
cd examples/basic-agent && uv sync && uv run python fail_run.py
```

In Cursor / Claude / Codex: *“Read the latest failed Debrix trace, explain the failure, suggest a fix.”*
