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
pnpm install
pnpm tauri dev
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

Phase 1 — Observe **in progress on this branch**: Python SDK instrumentation (1A), desktop trace list + waterfall + detail/filters (1B), and `examples/basic-agent` (1C).

### Demo: agent → waterfall

```bash
# terminal 1 — desktop app (OTLP :4318 + UI)
cd apps/desktop && pnpm install && pnpm tauri dev

# terminal 2 — instrumented agent
cd examples/basic-agent && uv sync && uv run python run.py
```

Open Debrix, select the `research_agent` trace, and inspect nested spans / messages.

Failure demo: `uv run python fail_run.py`, then enable **Failed only**.

### OTLP → SQLite smoke test (receiver only)

```bash
# terminal 1 — receiver only (writes ./debrix-otlp-listen.db)
cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml

# terminal 2 — send one span
cd packages/sdk-python && uv sync && uv run python ../../examples/otlp-hello/send_span.py

# verify
sqlite3 debrix-otlp-listen.db "SELECT name, debrix_kind, service_name FROM spans;"
```
