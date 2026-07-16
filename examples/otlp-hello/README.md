# otlp-hello

Tiny raw OpenTelemetry script that exports one span to Debrix on
`http://127.0.0.1:4318/v1/traces`. Used to prove the Phase 0.3 OTLP contract
before SQLite/UI work.

## Prerequisites

1. Debrix desktop app running (`cd apps/desktop && npm run tauri dev`)
2. SDK deps installed (`cd packages/sdk-python && uv sync`)

## Run

```bash
# from packages/sdk-python
uv run python ../../examples/otlp-hello/send_span.py
```

You should see a persist log in the app/listener terminal, and the span in SQLite:

```bash
sqlite3 debrix-otlp-listen.db "SELECT name, debrix_kind FROM spans;"
```
