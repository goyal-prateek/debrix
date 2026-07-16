# Debrix Desktop

macOS Tauri + React app (proprietary).

Receives OTLP/HTTP on `127.0.0.1:4318` (`POST /v1/traces`) and persists into SQLite (`debrix.db` in the app data directory). The Phase 0 UI is a simple span table dump; the waterfall comes in Phase 1.

See [OTLP Contract](../../docs/OTLP_Contract.md).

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

See the [Product Roadmap](../../docs/Product_Roadmap.md) Phase 0–1.
