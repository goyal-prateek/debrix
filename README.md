# Debrix App

Local-first AI Agent DevTools / Debugger for macOS (Tauri desktop).

**Desktop proprietary · SDK + IDE plugin open source**

This repo is the private app/examples tree. In the multi-root workspace it sits beside:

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
```

Product specs live in [Notion](https://app.notion.com/p/Debrix-3a33f7be0f4d808bad14f306c464bf5f) — see `AGENTS.md` for the structure map.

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
MCP: `http://127.0.0.1:17419/mcp` (see **Connections** in the app, ⌘4)

### 2. Connect Cursor

**One-click MCP** (Debrix desktop must be running):

[![Add Debrix MCP to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](cursor://anysphere.cursor-deeplink/mcp/install?name=debrix&config=eyJ1cmwiOiJodHRwOi8vMTI3LjAuMC4xOjE3NDE5L21jcCJ9)

Or open Debrix → **Connections** (⌘4) → **Add to Cursor**.

**Plugin** (MCP + skills): use the sibling [debrix-plugin](https://github.com/goyal-prateek/debrix-plugin) repo, or submit that URL to the [Cursor Marketplace](https://cursor.com/marketplace/publish).

```bash
# from workspace root (parent of this repo)
mkdir -p ~/.cursor/plugins/local
ln -sf "$(pwd)/debrix-plugin" ~/.cursor/plugins/local/debrix
```

Details: Notion → Engineering → APIs → IDE MCP Setup (see `AGENTS.md`).

### 3. Run a failing agent + ask Cursor

From the workspace root (sibling SDK checked out):

```bash
cd debrix-app/examples/basic-agent && uv sync && uv run python fail_run.py
```

In Debrix, open **Traces** (⌘2), promote the run, then reopen it from
**Failures** (⌘1). In Cursor: *“List my Debrix Failures and reopen the latest
investigation.”*

### Python SDK

```bash
pip install debrix
# or editable from sibling:
# cd ../debrix-sdk && uv sync --group dev
```

PyPI releases: tag `v*` on [debrix-sdk](https://github.com/goyal-prateek/debrix-sdk) (publishes via GitHub Actions).

## Docs

Authoritative product docs: [Debrix Notion](https://app.notion.com/p/Debrix-3a33f7be0f4d808bad14f306c464bf5f). Structure and fetch guidance: [`AGENTS.md`](./AGENTS.md).

| Topic | Notion path |
| ----- | ----------- |
| Roadmap | Knowledge Base → Product → Roadmap |
| IDE MCP Setup | Knowledge Base → Engineering → APIs → IDE MCP Setup |
| Architecture | Knowledge Base → Product → Architecture |
| Vision | Knowledge Base → Product → Vision |
| SDK strategy | Knowledge Base → Product → SDK |
| Tool Mocker | Knowledge Base → Product → Features → Tool Mocker |
| Replay | Knowledge Base → Product → Features → Deterministic Replay |
| Failure Workspace | Knowledge Base → Product → Architecture → Failure Workspace Domain Model |

## Status

Foundation, Traces, IDE MCP, Tool Mocks, Deterministic Replay, and the FW v1
Failure Workspace are implemented. FW v1 completed automated and full-app
manual acceptance on 26 July 2026. The next product-planning task is **FW v2 —
Controlled Branches**.

### OTLP → SQLite smoke test (receiver only)

```bash
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
```
