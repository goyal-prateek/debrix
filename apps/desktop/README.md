# Debrix Desktop

macOS Tauri + React app (proprietary).

Receives OTLP/HTTP on `127.0.0.1:17418` (`POST /v1/traces`) and MCP on `:17419` by default (canonical: [`packages/ports.json`](../../packages/ports.json)). Ports are configurable in the IDE panel when busy. Persists into SQLite (`debrix.db` in the app data directory). Phase 1 Observe UI: trace list, nested waterfall, span detail (attributes / messages / errors), and basic filters.

See [OTLP Contract](../../docs/OTLP_Contract.md) and [examples/basic-agent](../../examples/basic-agent/).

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

See the [Product Roadmap](../../docs/Product_Roadmap.md) Phase 1 (Observe).
