//! Handbook returned by `query_schema`.

pub fn handbook() -> String {
    r#"# Debrix SQLite schema (local MCP)

Engine: SQLite. Dialect: standard SQLite SELECT.

## Prefer structured tools first
1. `get_latest_failed_trace` / `list_traces`
2. `get_trace`
3. `get_span_messages`
4. Only then `query` for custom joins/aggregations

## Allowlisted relations
- `records` — denormalized spans (preferred for filters)
- `traces`, `spans`, `attributes`, `events`
- `payloads`, `payload_refs` — content-addressed message blobs (meta only; use get_span_messages for bodies)

## `records` columns
- span_id, trace_id, name, debrix_kind, status_code, service_name
- agent_name (from debrix.agent.name)
- start_time_unix_nano, duration_ns, has_error (1/0)

## Efficient filters
- Prefer trace_id, agent_name, name (span name), has_error, start_time_unix_nano
- Always LIMIT (server enforces max 100 by default, hard cap 500)
- Time window: pass start_timestamp/end_timestamp to `query` (applied when SQL uses `records`)

## Example
```sql
SELECT trace_id, name, agent_name, has_error, duration_ns
FROM records
WHERE has_error = 1 AND agent_name LIKE '%research%'
ORDER BY start_time_unix_nano DESC
```

## Stub source (`debrix.stub`)
- Attribute on stubbed spans: `mock` (Tool Mocker) or `replay` (Deterministic Replay)
- Prefer `get_trace` (span.stub / attributes) over inventing filters
- Example join:
```sql
SELECT s.span_id, s.name, a.value AS stub
FROM spans s
JOIN attributes a ON a.span_id = s.span_id AND a.key = 'debrix.stub'
WHERE a.value IN ('mock', 'replay')
LIMIT 50
```

## Rules
- SELECT only — no INSERT/UPDATE/DELETE/DDL
- Single statement — no semicolons / comments
- Full conversation bodies live in payload blobs, not giant attributes
"#
    .to_string()
}
