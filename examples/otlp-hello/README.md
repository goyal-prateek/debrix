# otlp-hello

Tiny raw OpenTelemetry script that exports one span to Debrix on
`http://127.0.0.1:17418/v1/traces`. Used to prove the Phase 0.3 OTLP contract
before SQLite/UI work.

## Prerequisites

1. Debrix desktop app running (`cd apps/desktop && pnpm tauri dev`)
2. Sibling `debrix-sdk` checked out (workspace) and deps installed

## Run

```bash
# from workspace root
cd debrix-sdk && uv sync
uv run python ../debrix-app/examples/otlp-hello/send_span.py
```

You should see a persist log in the app/listener terminal, and the span in SQLite:

```bash
sqlite3 debrix-otlp-listen.db "SELECT name, debrix_kind FROM spans;"
```
