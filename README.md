# Debrix App

Local-first AI Agent DevTools / Debugger for macOS (Tauri desktop).

**Desktop proprietary · SDK + IDE plugin open source**

This repo is the private app/docs/examples tree. In the multi-root workspace it sits beside:

| Repo | Role |
| ---- | ---- |
| [goyal-prateek/debrix-sdk](https://github.com/goyal-prateek/debrix-sdk) | Python SDK (`pip install debrix`) |
| [goyal-prateek/debrix-plugin](https://github.com/goyal-prateek/debrix-plugin) | Cursor / Claude / Codex plugin |

## Repo layout

```text
apps/desktop/          Tauri + React desktop app (OTLP :17418, MCP :17419)
apps/landing/          Marketing site (Astro + Vue)
packages/ports.json    Canonical default listen ports (desktop source of truth)
examples/basic-agent/  Demo agent (path-depends on sibling debrix-sdk)
docs/                  Product specs and roadmap
```

This repo is a **pnpm workspace**. Install once from the root.

## Quick start (5 minutes)

### 0. Install workspace deps

```bash
# from debrix-app root (pnpm 10.12.4 via packageManager field)
pnpm install
```

### 1. Desktop

```bash
pnpm dev:desktop
# or: pnpm --filter debrix-desktop tauri dev
```

OTLP ingest: `http://127.0.0.1:17418`  
MCP: `http://127.0.0.1:17419/mcp` (see **IDE** rail in the app, ⌘3)

### 2. Connect Cursor

**One-click MCP** (Debrix desktop must be running):

[![Add Debrix MCP to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9)

Or open Debrix → **IDE** (⌘3) → **Add to Cursor**.

**Plugin** (MCP + skills): use the sibling [debrix-plugin](https://github.com/goyal-prateek/debrix-plugin) repo, or submit that URL to the [Cursor Marketplace](https://cursor.com/marketplace/publish).

```bash
# from workspace root (parent of this repo)
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/debrix-plugin" ~/.cursor/plugins/local/debrix
```

Details: [IDE MCP Setup](./docs/IDE_MCP_Setup.md).

### 3. Run a failing agent + ask Cursor

From the workspace root (sibling SDK checked out):

```bash
cd debrix-app/examples/basic-agent && uv sync && uv run python fail_run.py
```

In Cursor: *“Read the latest failed Debrix trace, explain the failure, suggest a fix.”*

### Python SDK

```bash
pip install debrix
# or editable from sibling:
# cd ../debrix-sdk && uv sync --group dev
```

PyPI releases: tag `v*` on [debrix-sdk](https://github.com/goyal-prateek/debrix-sdk) (publishes via GitHub Actions).

## Docs

| Doc | Purpose |
| --- | ------- |
| [Product Roadmap](./docs/Product_Roadmap.md) | What to build, in what order |
| [IDE MCP Setup](./docs/IDE_MCP_Setup.md) | Cursor · Claude · Codex plugins + MCP |
| [Architecture & Product Spec (V2)](./docs/Architecture_Agent_Observability_v2.md) | MVP features and system shape |
| [Product Vision Evolution](./docs/Product_Vision_Evolution.md) | DevTools positioning and moats |
| [Python SDK Integration Strategy](./docs/Python_SDK_Integration_Strategy.md) | Instrumentation layers |
| [Tool Mocker Design](./docs/Tool_Mocker_Design.md) | Local + MCP tool interception |
| [Replay Design](./docs/Replay_Design.md) | Deterministic Replay (Mode A tool tape) |

## Status

Phase 0 — Foundation ✅ · Phase 1 — Observe ✅ · Phase 2 — IDE MCP + IDE plugins ✅ · Phase 3 — Tool Mocker ✅ · Phase 4 — Deterministic Replay (Mode A + Mode B) ✅

Next up: Phase 5 — Failure-to-Eval.

### OTLP → SQLite smoke test (receiver only)

```bash
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
```
