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
examples/real-agent-demo/  Three full Failure → experiment → verified-fix demos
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
cd debrix-app/examples/real-agent-demo
uv sync --group dev
# Configure the ignored .env as documented in the example README.
uv run debrix-real-demo run travel
```

In Debrix, open **Traces** (⌘2), promote the run, then reopen it from
**Failures** (⌘1). In Cursor: *“List my Debrix Failures and reopen the latest
investigation.”* The IDE agent can also preview a controlled boundary, create
and arm a root or nested branch, guide the running agent through its Waiting
breakpoint, and inspect the resulting bounded comparison through MCP. For a
real fix, it can define success, record the independently applied project
change, create a one-time no-override launch, record the matching outcome,
generate a durable regression, and rerun it entirely through MCP. Debrix
returns launch bindings; the user or coding agent still invokes the existing
project command.

The complete showcase lives in
[`examples/real-agent-demo`](./examples/real-agent-demo/README.md). It includes
travel, incident-triage, and support agents with real pinned OpenRouter calls,
deterministic local tools, nested subagents, single-variable experiments,
live source patches, no-override verification, and scripted MCP rehearsals.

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

Foundation, Traces, IDE MCP, Tool Mocks, Deterministic Replay, the FW v1
Failure Workspace, FW v2 Controlled Branches, and FW v3 Verified Fix are
complete. FW v3 adds immutable outcome and actual-change revisions, a managed
no-override SDK path, service-owned Fixed proof, durable project-owned
regression recipes, and full Desktop/MCP lifecycle parity. Debrix never
launches project commands or external validators. Gate is the next product
stage; public desktop distribution remains intentionally unavailable until
that work is complete.

### OTLP → SQLite smoke test (receiver only)

```bash
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
```
