# Debrix

Local-first AI Agent DevTools / Debugger for macOS.

**SDK open source · Desktop app proprietary**

## Repo layout

```text
apps/desktop/          Tauri + React desktop app
packages/sdk-python/   Open-source Debrix Python SDK
examples/basic-agent/  Demo agent used across phases
docs/                  Product specs and roadmap
```

## Quick start

### Desktop

```bash
cd apps/desktop
npm install
npm run tauri dev
```

### Python SDK

```bash
cd packages/sdk-python
uv sync --group dev
uv run python -c "import debrix; print(debrix.__version__)"
```

## Docs

| Doc | Purpose |
| --- | ------- |
| [Product Roadmap](./docs/Product_Roadmap.md) | What to build, in what order |
| [Architecture & Product Spec (V2)](./docs/Architecture_Agent_Observability_v2.md) | MVP features and system shape |
| [Product Vision Evolution](./docs/Product_Vision_Evolution.md) | DevTools positioning and moats |
| [Python SDK Integration Strategy](./docs/Python_SDK_Integration_Strategy.md) | Instrumentation layers |
| [Tool Mocker Design](./docs/Tool_Mocker_Design.md) | Local + MCP tool interception |

## Status

Phase 0 — Foundation **complete**: monorepo, semantic model, OTLP/HTTP on `:4318`, SQLite ingest, and a table-dump UI. Next: Phase 1 Observe (SDK decorators + waterfall).

### OTLP → SQLite smoke test

```bash
# terminal 1 — receiver only (writes ./debrix-otlp-listen.db)
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml

# terminal 2 — send one span
cd packages/sdk-python && uv sync && uv run python ../../examples/otlp-hello/send_span.py

# verify
sqlite3 debrix-otlp-listen.db "SELECT name, debrix_kind, service_name FROM spans;"
```
