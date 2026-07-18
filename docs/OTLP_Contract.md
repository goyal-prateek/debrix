# Debrix OTLP Contract

> **Doc map**
>
> - [Semantic Model](./Semantic_Model.md) — span kinds and `debrix.*` attributes carried inside OTLP spans
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — local OTel receiver on `:17418`
> - [Product Roadmap](./Product_Roadmap.md) — Phase 0 step 3
> - **This doc** — transport contract between the Debrix SDK (and any OTLP client) and the desktop app

------------------------------------------------------------------------

## Endpoint

| Item | Value |
| ---- | ----- |
| Host | `127.0.0.1` (localhost only) |
| Port | `17418` |
| Protocol | OTLP/HTTP |
| Traces path | `POST /v1/traces` |
| Payloads path | `POST /v1/payloads` |
| Tool Mocker path | `POST /mocks/resolve` (same port; see [Tool Mocker Design](./Tool_Mocker_Design.md) §9) |
| Full traces URL | `http://127.0.0.1:17418/v1/traces` |
| Full payloads URL | `http://127.0.0.1:17418/v1/payloads` |

Canonical defaults (and MCP port) live in [`packages/ports.json`](../packages/ports.json). Debrix may listen on different ports if the defaults are busy or the user overrides them — use the URLs shown in the desktop app.

Debrix does **not** expose OTLP/gRPC (`4317`) in v1. Metrics and logs endpoints are out of scope for Phase 0.

------------------------------------------------------------------------

## Payload formats (traces)

The receiver accepts both encodings on the same port, multiplexed by `Content-Type`:

| Content-Type | Encoding |
| ------------ | -------- |
| `application/x-protobuf` | Binary Protobuf `ExportTraceServiceRequest` (**default** for the Debrix SDK and the hello script) |
| `application/json` | JSON-encoded `ExportTraceServiceRequest` |

Successful responses use the same `Content-Type` as the request and return an empty `ExportTraceServiceResponse` (HTTP 200).

Clients MAY send `Content-Encoding: gzip`. The receiver decompresses before decode.

**Body size:** `/v1/traces` is for **span metadata** (previews, refs, tool replay keys). Default max body is **16 MiB** after decompression. Full conversation bodies must **not** be embedded as giant span attributes; use `/v1/payloads` instead.

Ingest is **queue-then-ACK**: the handler persists the export to a disk queue and returns 200; a background worker decodes and writes SQLite. Failed later persistence is surfaced via app health status (not necessarily the HTTP response).

------------------------------------------------------------------------

## Conversation payloads (`POST /v1/payloads`)

Full message/response JSON for Observe, IDE MCP, and Failure-to-Eval.

| Item | Value |
| ---- | ----- |
| Method / path | `POST /v1/payloads` |
| Body | Raw payload bytes (typically gzip-compressed UTF-8 JSON) |
| `Content-Type` | `application/json` or `application/octet-stream` |
| `Content-Encoding` | `gzip` recommended above a few KB |
| `X-Debrix-Sha256` | Required. Lowercase hex SHA-256 of the **uncompressed** body |
| `X-Debrix-Kind` | Optional. `messages` or `response` |
| `X-Debrix-Trace-Id` | Optional. Hex trace id for Memory grouping |
| `X-Debrix-Agent-Name` | Optional. `debrix.agent.name` for Memory tab grouping (preferred) |
| `X-Debrix-Service-Name` | Optional. `service.name` fallback when agent name is absent |

Behavior:

- Stream body to a temp file, decompress if needed, verify SHA-256, rename into the content-addressed blob store (`payloads/<sha256>.json` or `.json.gz`).
- Idempotent: re-upload of the same hash returns 200 without duplicating storage.
- Hard reject above `max_payload_bytes` (~200MB uncompressed) with HTTP 413.
- Index row in SQLite `payloads` table for Memory tab / lazy UI load.

Spans reference blobs via `debrix.messages.blob_ref` / `debrix.response.blob_ref` (`sha256:<hex>`). See [Semantic Model](./Semantic_Model.md).

**Replay note:** Deterministic Replay (Phase 4 Mode A) uses `debrix.replay.input` / `debrix.replay.output` / `debrix.replay.sequence_index` on tool/MCP spans, and may respond to `POST /mocks/resolve` with `action: "replay"`. Conversation blobs are not required for tool-tape replay. See [Replay Design](./Replay_Design.md).

------------------------------------------------------------------------

## Client configuration

### Debrix Python SDK

```python
from debrix import configure

configure()  # OTLP/HTTP → http://127.0.0.1:17418; full message capture by default
```

Capture policy (see Semantic Model):

```bash
export DEBRIX_CAPTURE_MESSAGES=full   # full | preview | off
export DEBRIX_MAX_PAYLOAD_BYTES=209715200
export DEBRIX_PREVIEW_CHARS=4096
```

Override the Debrix SDK OTLP endpoint via a Debrix-specific env var (not
`OTEL_EXPORTER_OTLP_ENDPOINT`, which would also redirect other OTel exporters):

```bash
export DEBRIX_OTLP_ENDPOINT=http://127.0.0.1:17418
```

Raw OpenTelemetry clients (no Debrix SDK) may still use the standard
`OTEL_EXPORTER_OTLP_ENDPOINT` / `OTEL_EXPORTER_OTLP_PROTOCOL` vars.

### Raw OpenTelemetry (no Debrix SDK)

See `examples/otlp-hello/send_span.py` — a minimal script that exports one span with `debrix.span.kind=custom` to prove the wire contract before UI/SQLite work. Large prompts should still use `/v1/payloads` + blob refs.

------------------------------------------------------------------------

## Span attributes

OTLP carries standard OTel fields (trace id, span id, name, timestamps, status, events). Debrix-specific meaning is layered via attributes defined in [Semantic Model](./Semantic_Model.md), especially:

- `debrix.span.kind` — required for Debrix-aware spans
- `debrix.messages.preview` / `debrix.messages.blob_ref` — conversation preview + blob
- other `debrix.*` keys as documented

------------------------------------------------------------------------

## Persistence

Successful exports are written to local SQLite (`traces`, `spans`, `attributes`, `events`, `payloads`). Full conversation bodies live as files under the app-data `payloads/` directory. The desktop app stores the DB under the OS app-data directory as `debrix.db`. The standalone `otlp_listen` example writes `./debrix-otlp-listen.db`.

The **Memory** UI surfaces disk usage (total → agent → conversation) and supports delete / truncate of payload blobs.

## Phase boundary

| In Phase 0 | Later (Observe + payload hardening) |
| ---------- | ------------------------------------ |
| Listen on `:17418` + persist to SQLite | Waterfall UI, blob store, Memory tab |
| Accept `/v1/traces` (protobuf + JSON) | `/v1/payloads`, gzip, queue-ACK ingest |
| Attribute/event unpack into tables | Lazy full-message load in SpanDetail |
