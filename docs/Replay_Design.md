# Deterministic Replay Design (Mode A)

**Status:** Implemented (Phase 4). Mode B (LLM stub) is Phase 4.1 / Pro.

> **Doc map**
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — §2.4
> - [Product Roadmap](./Product_Roadmap.md) — Phase 4 build order
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — shared interception hook (§8)
> - **This doc** — how Mode A tool-tape replay works

---

# 1. Goal

Reproduce tool-side agent behavior by feeding **recorded tool/MCP outputs** from a historical trace into a new local run. The LLM remains live.

**In scope (Mode A)**

- Local `@trace_tool` and `MockableClient` MCP calls
- Per-tool FIFO of recorded outputs (ordered by `debrix.replay.sequence_index`)
- App-orchestrated session: UI arms → developer re-runs agent → resolve serves tape

**Out of scope (Mode B / later)**

- Stubbing LLM responses from `record_messages` / response blobs
- Forcing the model to call tools in the exact historical order
- Concurrent multi-session replay

---

# 2. Shared Hook with Tool Mocker

Replay reuses the same interception points as mocks — no second stub system.

```text
LLM decides: call lookup(...)  or  MCP tool query(...)
        │
        ▼
Debrix tool hook  (@trace_tool  or  MockableClient)
        │
        ├─ POST /mocks/resolve
        │
        ├─ Active replay session + matching tape entry?
        │     → action: replay  (recorded result or error)
        │       emit span with debrix.replayed=true
        │
        ├─ Else enabled mock rule?
        │     → action: mock
        │       emit span with debrix.mocked=true
        │
        └─ Else passthrough → real tool / live MCP
```

When a session is `armed` or `running`, **replay beats mock rules** for matching tools.

---

# 3. Capture (tape source)

On every `@trace_tool` / `MockableClient` call the SDK records:

| Attribute | Meaning |
| --------- | ------- |
| `debrix.replay.input` | Bound args (JSON) |
| `debrix.replay.output` | Return value or `{error, message}` (JSON) |
| `debrix.replay.sequence_index` | Agent-scoped counter (0, 1, 2, …) |

Conversation payloads are **not** required for Mode A.

**Legacy traces** without `sequence_index` are ordered by span `start_time_unix_nano` when building a tape.

---

# 4. Session model

SQLite table `replay_sessions`:

| Field | Notes |
| ----- | ----- |
| `source_trace_id` | Trace whose tool/MCP spans form the tape |
| `mode` | `tools_only` (Mode A) |
| `status` | `armed` → `running` → `completed` \| `cancelled` |
| `tape_json` | Ordered entries `{kind, name, server?, sequence_index, output_json}` |
| `cursor_json` | Per-tool consumed counts (`kind\|name\|server` → next index) |
| `result_trace_id` | Newest matching agent run after session start |
| `diff_json` | Source vs result status summary |

**v1:** only one active (`armed`/`running`) session at a time.

**Match strategy:** for each resolve `(kind, name, server?)`, return the next unused tape entry for that key (FIFO). Unknown or exhausted tools → fall through to mocks / live.

---

# 5. App ↔ SDK contract

Resolve still shares the OTLP HTTP port (`:17418`):

```text
SDK  →  POST  http://127.0.0.1:17418/mocks/resolve
        body: { kind: "tool"|"mcp", name, server?, arguments }
        ←  { "action": "passthrough" }
           | { "action": "mock", ... }
           | { "action": "replay", result?, error?: { kind, message } }
```

- Replay is available even when the Tool Mocker master switch is off.
- Resolve timeout (~200ms) → passthrough (never block the agent on Debrix).
- Debrix must be running for replay to work.

---

# 6. UI

On Observe → Waterfall header:

1. **Replay** on a selected trace (enabled when the tape is non-empty)
2. Status chip while armed/running + **Cancel**
3. Banner on complete: one-line diff + **Open result run**

Waterfall shows a **replayed** badge (`debrix.replayed=true`), distinct from **mocked**.

---

# 7. Determinism boundaries (v1)

| Deterministic | Not deterministic |
| ------------- | ----------------- |
| Tool / MCP return values (and recorded errors) from the tape | LLM tokens / tool-call choices |
| Per-tool output order for repeated calls of the same tool | Global call order if the live LLM reorders tools |
| Span tree shape for tools that were stubbed | Timing (no recorded delays on replay unless added later) |

**Demo:** `examples/basic-agent/replay_run.py` — flaky in-process tool without Replay; frozen tool I/O with Replay armed.

---

# 8. Phase 4.1 preview

Mode B: also stub LLM spans from recorded messages/responses for true end-to-end determinism. Roadmap treats this as Phase 4.1 / Pro.
