# Debrix IDE plugin (Cursor · Claude Code · Codex)

One package, three hosts — MCP + skills under `skills/` (single copy each).

```text
apps/ide-plugin/
├── .cursor-plugin/plugin.json
├── .claude-plugin/plugin.json + marketplace.json
├── .codex-plugin/plugin.json
├── mcp.json                 # Cursor
├── .mcp.json                # Codex / Claude (http type)
└── skills/
    ├── debrix-debug/SKILL.md       # inspect local traces via MCP
    └── debrix-instrument/SKILL.md  # pip install + SDK instrumentation
```

**Prerequisite:** Debrix desktop running (`http://127.0.0.1:17419/mcp`).

## One-click Cursor MCP (tools only)

[![Add Debrix MCP to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9)

## Cursor plugin (MCP + skill)

```bash
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/apps/ide-plugin" ~/.cursor/plugins/local/debrix
# Reload Window in Cursor
```

## Claude Code plugin

```text
/plugin marketplace add ./apps/ide-plugin
/plugin install debrix@debrix-plugins
```

```bash
claude plugin marketplace add ./apps/ide-plugin
claude plugin install debrix@debrix-plugins
```

## Codex plugin

Repo marketplace: `.agents/plugins/marketplace.json` → `./apps/ide-plugin`.

Open Codex → **Plugins** → install **Debrix**, or:

```bash
codex plugin marketplace add ./
```

## Portable skills (without full plugin)

```bash
cp -R apps/ide-plugin/skills/debrix-debug ~/.claude/skills/debrix-debug
cp -R apps/ide-plugin/skills/debrix-instrument ~/.claude/skills/debrix-instrument
```

Full setup: [docs/IDE_MCP_Setup.md](../../docs/IDE_MCP_Setup.md)
