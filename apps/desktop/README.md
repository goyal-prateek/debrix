# Debrix Desktop

macOS Tauri + React app (proprietary).

Receives OTLP/HTTP on `127.0.0.1:17418` (`POST /v1/traces`) and MCP on `:17419` by default (canonical: [`packages/ports.json`](../../packages/ports.json)). Ports are configurable in Connections when busy. Persists into SQLite (`debrix.db` in the app data directory).

The desktop opens on the Failure Workspace: durable immutable evidence,
investigation notebooks, activity provenance, reproduction history, nested
diagnostic branches, and a canonical Verification tab. Verification records a
user-owned success contract and actual change, creates one-time managed
no-override launch bindings, stores immutable outcome/Fixed proof, and derives
rerunnable regression recipes.

The local MCP service exposes the same Rust verification and regression
lifecycle as Desktop, including immutable authoring, attempt/evidence reads,
typed validator results, the closed trace-predicate evaluator, regression
history, reruns, and Verification focus links. Debrix never runs the user's
project command, recipe, or external validator; the user or coding agent owns
that invocation. Traces remains the standalone run inbox and promotion source.
Tool Mocks, Connections, Appearance, and Data & Capture remain independent
workspaces.

See Notion → Engineering → APIs → OTLP Contract (root `AGENTS.md`) and
[examples/real-agent-demo](../../examples/real-agent-demo/).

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
