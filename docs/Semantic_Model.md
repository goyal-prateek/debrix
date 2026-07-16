# Debrix Semantic Model (Shared Contract)

> **Doc map**
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — where these spans land (OTel receiver, SQLite, MCP)
> - [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) — SDK layering that emits these attributes
> - [Product Roadmap](./Product_Roadmap.md) — Phase 0 step 2 defines this contract
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — uses `debrix.mocked` and replay keys
> - **This doc** — the one vocabulary shared by the SDK (emitter) and desktop app (consumer)

This is the single source of truth for Debrix span kinds and attribute keys. The Python SDK (`debrix.semconv`) and the desktop Rust crate (`semconv.rs`) mirror these strings exactly. Change them here first, then update both implementations.

Design principle (from the SDK strategy): the **agent runtime** is the unit of observability, not the individual LLM call. Everything maps into a small, provider-agnostic model.

------------------------------------------------------------------------

## 1. Span kinds

Every Debrix span carries a `debrix.span.kind` attribute set to one of the following lowercase string values:

| Kind | Value | Use when |
| ---- | ----- | -------- |
| Agent | `agent` | An agent or sub-agent boundary (a reasoning loop / role). Root of a logical unit of work. |
| LLM | `llm` | A single model call (prompt in, completion out). |
| Tool | `tool` | A local tool/function the model invoked (codebase function via `@trace_tool`). |
| MCP | `mcp` | A call to an MCP server tool via an MCP client. |
| Memory | `memory` | A read/write against a memory or vector store. |
| Evaluation | `evaluation` | An eval/scoring step over a prior run or output. |
| Human | `human` | A human-in-the-loop interaction (approval, input, review). |
| Custom | `custom` | Anything that does not fit the above; a generic labeled span. |

Spans nest naturally: a `tool` or `llm` span is typically a child of an `agent` span via OpenTelemetry context propagation.

------------------------------------------------------------------------

## 2. Attribute keys

All Debrix-owned keys use the `debrix.` prefix. Standard OpenTelemetry keys (span name, status, `exception.*` events) are used as-is and are not redefined here.

### Identity

| Key | Type | Meaning |
| --- | ---- | ------- |
| `debrix.span.kind` | string | One of the span-kind values in §1. Required on every Debrix span. |
| `debrix.agent.name` | string | Logical agent name (on `agent` spans). |
| `debrix.tool.name` | string | Tool/function name (on `tool` spans). |
| `debrix.mcp.server` | string | MCP server identifier (on `mcp` spans). |
| `debrix.mcp.tool` | string | MCP tool name within the server (on `mcp` spans). |

### Messages / response (opt-in payloads)

Payload capture is opt-in per the SDK strategy. When recorded, these hold JSON-encoded strings.

| Key | Type | Meaning |
| --- | ---- | ------- |
| `debrix.messages` | string (JSON) | Ordered messages for the span. Shape defined in §3. |
| `debrix.response` | string (JSON) | Model output / structured response, including tokens when available. |

### Status / errors

Failure state rides on the standard OTel span status (`ERROR`) plus `exception.*` span events. Debrix adds one UI-friendly key:

| Key | Type | Meaning |
| --- | ---- | ------- |
| `debrix.error.summary` | string | Short human-readable one-liner for the waterfall/detail UI. Set only when there is an error worth summarizing. |

### Mock / replay / eval (reserved, defined now)

These keys are consumed in later phases (Tool Mocker = Phase 3, Replay = Phase 4, Failure-to-Eval = Phase 5). They are defined here so the vocabulary is stable and Phase 0.3 ingest never has to rename anything.

| Key | Type | Meaning |
| --- | ---- | ------- |
| `debrix.mocked` | bool | `true` when the span's result came from a Tool Mocker rule instead of the real implementation. |
| `debrix.replay.input` | string (JSON) | Recorded tool/MCP input captured for deterministic replay. |
| `debrix.replay.output` | string (JSON) | Recorded tool/MCP output to feed back during replay. |
| `debrix.replay.sequence_index` | int | Position of this span in the recorded tool sequence. |
| `debrix.eval.source_trace_id` | string | Trace id a generated eval case was extracted from. |

------------------------------------------------------------------------

## 3. Message JSON shape

`debrix.messages` is a JSON array of message objects:

```json
[
  { "role": "system|user|assistant|tool", "content": "...", "name": "optional tool name" }
]
```

- `role` — one of `system`, `user`, `assistant`, `tool`.
- `content` — string payload.
- `name` — optional; the tool name when `role` is `tool`.

`debrix.response` is a JSON object left intentionally loose for Phase 0.2 (model output and, when available, token/usage fields). It is firmed up in Phase 1 alongside `record_response`.

------------------------------------------------------------------------

## 4. OpenInference compatibility (mapping only)

Debrix does not depend on OpenInference packages in Phase 0. It documents a mapping so OpenInference-instrumented spans can be interpreted, and so a thin helper can be added later.

| OpenInference span kind | Debrix `debrix.span.kind` |
| ----------------------- | ------------------------- |
| `AGENT` | `agent` |
| `LLM` | `llm` |
| `TOOL` | `tool` |
| `RETRIEVER` / `EMBEDDING` | `memory` |
| `EVALUATOR` | `evaluation` |

Debrix-only kinds (`mcp`, `human`, `custom`) have no OpenInference equivalent and remain expressed via `debrix.span.kind`.

------------------------------------------------------------------------

## Implementations

| Surface | Location | Role |
| ------- | -------- | ---- |
| Python constants | `packages/sdk-python/src/debrix/semconv.py` (`SpanKind`, `Attr`) | Emitter side (Phase 1 instrumentation) |
| Rust constants | `apps/desktop/src-tauri/src/semconv.rs` | Consumer side (Phase 0.3+ ingest) |

Keep all three (this doc, Python, Rust) in lockstep.
