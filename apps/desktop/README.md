# Debrix Desktop

macOS Tauri + React app (proprietary).

Receives OTLP/HTTP on `127.0.0.1:17418` (`POST /v1/traces`) and MCP on `:17419` by default (canonical: [`packages/ports.json`](../../packages/ports.json)). Ports are configurable in Connections when busy. Persists into SQLite (`debrix.db` in the app data directory).

The desktop opens on the Failure Workspace: durable immutable evidence,
investigation notebooks, activity provenance, and reproduction history. Traces
remains the standalone run inbox and promotion source. Tool Mocks, Connections,
Appearance, and Data & Capture remain independent workspaces.

See Notion → Engineering → APIs → OTLP Contract (root `AGENTS.md`) and [examples/basic-agent](../../examples/basic-agent/).

## Prerequisites

- Node.js 20+
- pnpm 10+
- Rust toolchain (1.88+; `rustup update stable`)
- Xcode Command Line Tools

## Develop

```bash
pnpm install
pnpm tauri dev
```

## Build

```bash
pnpm tauri build
```

See Notion → Product → Roadmap and Product → Architecture → Failure Workspace
Domain Model.
