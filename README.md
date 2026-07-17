# Debrix

Local-first AI Agent DevTools / Debugger for macOS.

**SDK open source · Desktop app proprietary**

## Repo layout

```text
apps/desktop/              Tauri + React desktop app (OTLP :17418, MCP :17419)
apps/ide-plugin/           Cursor + Claude Code + Codex plugin (public: goyal-prateek/debrix-plugin)
packages/ports.json        Canonical default listen ports (single source of truth)
packages/sdk-python/       Open-source Debrix Python SDK (public: goyal-prateek/debrix-sdk)
examples/basic-agent/      Demo agent used across phases
docs/                      Product specs and roadmap
```

## Quick start (5 minutes)

### 1. Desktop

```bash
cd apps/desktop
pnpm install
pnpm tauri dev
```

OTLP ingest: `http://127.0.0.1:17418`  
MCP: `http://127.0.0.1:17419/mcp` (see **IDE** rail in the app, ⌘3)

### 2. Connect Cursor

**One-click MCP** (Debrix desktop must be running):

[![Add Debrix MCP to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9)

Or open Debrix → **IDE** (⌘3) → **Add to Cursor**.

**Plugins (MCP + `debrix-debug` / `debrix-instrument` skills):**

Public repo: [goyal-prateek/debrix-plugin](https://github.com/goyal-prateek/debrix-plugin)  
Working copy: `apps/ide-plugin` (sync with `./scripts/publish-plugin.sh`).

```bash
# local Cursor install from this monorepo
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/apps/ide-plugin" ~/.cursor/plugins/local/debrix

# sync public mirror via PR
./scripts/publish-plugin.sh sync
```

Details: [IDE MCP Setup](./docs/IDE_MCP_Setup.md).

### 3. Run a failing agent + ask Cursor

```bash
cd examples/basic-agent && uv sync && uv run python fail_run.py
```

In Cursor: *“Read the latest failed Debrix trace, explain the failure, suggest a fix.”*

### Python SDK

Public source: [goyal-prateek/debrix-sdk](https://github.com/goyal-prateek/debrix-sdk)  
Working copy: `packages/sdk-python` (source of truth; sync/publish with the script below).

```bash
pip install debrix

# monorepo editable install
cd packages/sdk-python
uv sync --group dev
uv run python -c "import debrix; print(debrix.__version__)"

# sync public mirror via PR (merge on GitHub), then tag for PyPI
./scripts/publish-sdk.sh sync             # open/update PR → debrix-sdk main
./scripts/publish-sdk.sh release          # tests + sync PR (version from pyproject.toml)
./scripts/publish-sdk.sh tag              # after merge: tag v$VERSION → PyPI CI
```

## Docs

| Doc | Purpose |
| --- | ------- |
| [Product Roadmap](./docs/Product_Roadmap.md) | What to build, in what order |
| [IDE MCP Setup](./docs/IDE_MCP_Setup.md) | Cursor · Claude · Codex plugins + MCP |
| [Architecture & Product Spec (V2)](./docs/Architecture_Agent_Observability_v2.md) | MVP features and system shape |
| [Product Vision Evolution](./docs/Product_Vision_Evolution.md) | DevTools positioning and moats |
| [Python SDK Integration Strategy](./docs/Python_SDK_Integration_Strategy.md) | Instrumentation layers |
| [Tool Mocker Design](./docs/Tool_Mocker_Design.md) | Local + MCP tool interception |

## Status

Phase 0 — Foundation ✅ · Phase 1 — Observe ✅ · Phase 2 — IDE MCP + IDE plugins ✅

Next up: Phase 3 — Tool Mocker.

### OTLP → SQLite smoke test (receiver only)

```bash
# terminal 1 — receiver only (writes ./debrix-otlp-listen.db)
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
```
