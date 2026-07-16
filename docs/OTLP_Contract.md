# Debrix OTLP Contract

> **Doc map**
>
> - [Semantic Model](./Semantic_Model.md) — span kinds and `debrix.*` attributes carried inside OTLP spans
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — local OTel receiver on `:4318`
> - [Product Roadmap](./Product_Roadmap.md) — Phase 0 step 3
> - **This doc** — transport contract between the Debrix SDK (and any OTLP client) and the desktop app

------------------------------------------------------------------------

## Endpoint

| Item | Value |
| ---- | ----- |
| Host | `127.0.0.1` (localhost only) |
| Port | `4318` |
| Protocol | OTLP/HTTP |
| Traces path | `POST /v1/traces` |
| Full URL | `http://127.0.0.1:4318/v1/traces` |

Debrix does **not** expose OTLP/gRPC (`4317`) in v1. Metrics and logs endpoints are out of scope for Phase 0.

------------------------------------------------------------------------

## Payload formats

The receiver accepts both encodings on the same port, multiplexed by `Content-Type`:

| Content-Type | Encoding |
| ------------ | -------- |
| `application/x-protobuf` | Binary Protobuf `ExportTraceServiceRequest` (**default** for the Debrix SDK and the hello script) |
| `application/json` | JSON-encoded `ExportTraceServiceRequest` |

Successful responses use the same `Content-Type` as the request and return an empty `ExportTraceServiceResponse` (HTTP 200).

Optional: clients MAY send `Content-Encoding: gzip`; Phase 0.3 accepts uncompressed bodies. Gzip support can land with ingest hardening later.

------------------------------------------------------------------------

## Client configuration

### Debrix Python SDK

```python
from debrix import configure

configure()  # OTLP/HTTP → http://127.0.0.1:4318
```

Override via env (standard OpenTelemetry vars), e.g.:

```bash
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4318
export OTEL_EXPORTER_OTLP_PROTOCOL=http/protobuf
```

### Raw OpenTelemetry (no Debrix SDK)

See `examples/otlp-hello/send_span.py` — a minimal script that exports one span with `debrix.span.kind=custom` to prove the wire contract before UI/SQLite work.

------------------------------------------------------------------------

## Span attributes

OTLP carries standard OTel fields (trace id, span id, name, timestamps, status, events). Debrix-specific meaning is layered via attributes defined in [Semantic Model](./Semantic_Model.md), especially:

- `debrix.span.kind` — required for Debrix-aware spans
- other `debrix.*` keys as documented

------------------------------------------------------------------------

## Persistence (Phase 0.4)

Successful exports are written to local SQLite (`traces`, `spans`, `attributes`, `events`). The desktop app stores the DB under the OS app-data directory as `debrix.db`. The standalone `otlp_listen` example writes `./debrix-otlp-listen.db`.

## Phase boundary

| In Phase 0 | Phase 1 Observe |
| ---------- | --------------- |
| Listen on `:4318` + persist to SQLite | Waterfall UI (trace list, nested hierarchy, detail panel) |
| Accept `/v1/traces` (protobuf + JSON) | SDK decorators (`trace_agent`, etc.) + `examples/basic-agent` |
| Attribute/event unpack into tables | Filters (failed only, agent name, time range) |
| Table-dump UI of stored spans | Replaced by Observe UI |
