# IDE MCP Setup (Phase 2)

Debrix exposes a **local Streamable HTTP MCP** server while the desktop app is running:

| Service | Address |
| ------- | ------- |
| OTLP ingest | `http://127.0.0.1:17418` |
| MCP | `http://127.0.0.1:17419/mcp` |

Canonical defaults: [`packages/ports.json`](../packages/ports.json). If Debrix shows different ports (busy port / user override), use the URLs from the app’s **IDE** panel.

Prerequisite: **Debrix desktop must be open**.

IDE plugin (Cursor + Claude Code + Codex) lives in the sibling public repo:

- [goyal-prateek/debrix-plugin](https://github.com/goyal-prateek/debrix-plugin)
- Skills: `debrix-debug`, `debrix-instrument`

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
# from workspace root
git clone https://github.com/goyal-prateek/debrix-plugin.git   # if needed
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/debrix-plugin" ~/.cursor/plugins/local/debrix
# Reload Window in Cursor
```

Marketplace submission URL: `https://github.com/goyal-prateek/debrix-plugin`

### 3. Claude Code plugin

```text
/plugin marketplace add https://github.com/goyal-prateek/debrix-plugin
/plugin install debrix@debrix-plugins
```

CLI:

```bash
claude plugin marketplace add https://github.com/goyal-prateek/debrix-plugin
claude plugin install debrix@debrix-plugins
```

### 4. Codex plugin

```bash
codex plugin marketplace add https://github.com/goyal-prateek/debrix-plugin
```

Then **Plugins** → install **Debrix**.

For local monorepo-style Codex while developing this app, `.agents/plugins/marketplace.json` points at the sibling `../debrix-plugin`.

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

Claude / Codex often prefer `"type": "http"` alongside `url` (see `debrix-plugin/.mcp.json`).

### 6. Portable skills

```bash
git clone https://github.com/goyal-prateek/debrix-plugin.git
cp -R debrix-plugin/skills/debrix-debug ~/.claude/skills/debrix-debug
cp -R debrix-plugin/skills/debrix-instrument ~/.claude/skills/debrix-instrument
```
