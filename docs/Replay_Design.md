# Deterministic Replay Design (Mode A + Mode B)

**Status:** Mode A (Phase 4) and Mode B selective LLM stub (Phase 4.1) implemented. Mode B is a Pro surface (`advanced_replay_enabled`).

> **Doc map**
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — §2.4
> - [Product Roadmap](./Product_Roadmap.md) — Phase 4 / 4.1 build order
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — shared interception hook (§8)
> - **This doc** — Mode A tool tape + Mode B LLM stubbing

---

# 1. Goal

Reproduce agent runs by feeding **recorded tool/MCP outputs** (Mode A) and optionally **recorded LLM responses** (Mode B) into a new local run.

**In scope**

- Local `@trace_tool` and `MockableClient` MCP calls (Mode A)
- Opt-in `debrix.llm.complete` for LLM resolve (Mode B)
- Per-key FIFO / positional consume (ordered by `debrix.replay.sequence_index`)
- App-orchestrated session: UI arms → developer re-runs agent → resolve serves tape
- **Selective LLM stubbing:** pin a subset of historical LLM calls; unpinned calls stay live

**Out of scope**

- Forcing the model to call tools in the exact historical order
- Concurrent multi-session replay
- Auto-intercepting raw OpenAI/Anthropic clients (must use Debrix helpers)
- Selective tool stubbing (tools remain full-tape Mode A)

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
        │       emit span with debrix.stub=replay
        │
        ├─ Else enabled mock rule?
        │     → action: mock
        │       emit span with debrix.stub=mock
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
| `mode` | `tools_only` (Mode A) or `with_llm` (Mode B) |
| `status` | `armed` → `running` → `completed` \| `cancelled` |
| `tape_json` | Ordered entries `{kind, name, server?, sequence_index, output_json, enabled, span_id?, preview?}` |
| `cursor_json` | Per-key consumed counts (`kind\|name\|server` → next index) |
| `result_trace_id` | Newest matching agent run after session start |
| `diff_json` | Source vs result status summary |

**v1:** only one active (`armed`/`running`) session at a time.

**Match strategy:** for each resolve `(kind, name, server?)`, take the next tape entry for that key (positional FIFO) and **always advance the cursor**.

- `enabled=true` → `action: replay` with recorded output
- `enabled=false` (LLM selective) → `action: passthrough`, **skip mock rules** (live provider)
- No matching entry → fall through to mock rules / live

---

# 5. App ↔ SDK contract

Resolve still shares the OTLP HTTP port (`:17418`):

```text
SDK  →  POST  http://127.0.0.1:17418/mocks/resolve
        body: { kind: "tool"|"mcp"|"llm", name, server?, arguments }
        ←  { "action": "passthrough" }
           | { "action": "mock", ... }
           | { "action": "replay", result?, error?: { kind, message } }
```

- Replay is available even when the Tool Mocker master switch is off.
- Resolve timeout (~200ms) → passthrough (never block the agent on Debrix).
- Debrix must be running for replay to work.
- LLM Mode B requires `debrix.llm.complete` (or equivalent) at the call site.

---

# 6. UI

On Observe → Waterfall header:

1. **Replay** opens an arm dialog:
   - **Tools only** (Mode A)
   - **Tools + LLM** (Mode B, when `advanced_replay_enabled` and the trace has LLM payloads)
2. Mode B shows a checklist of LLM tape entries (preview + sequence). Default: all pinned. Select all / none supported.
3. Status chip while armed/running + **Cancel** (includes `LLM pinned K/L` for Mode B)
4. Banner on complete: one-line diff + **Open result run**

Waterfall shows a **replayed** badge (`debrix.stub=replay`) only on calls that were actually stubbed.

---

# 7. Mode B (LLM stub) details

**Capture prerequisites**

- Prefer `debrix.replay.output` on LLM spans (written by `debrix.llm.complete`)
- Else inline `debrix.response` or full blob via `debrix.response.blob_ref`
- Truncated-only blobs are skipped (need full capture mode)

**SDK**

```python
from debrix.llm import complete

def complete_with_provider(messages):
    ...
    return content, usage, model_name

answer = complete(messages, name="complete", call=complete_with_provider)
```

**Selective stubbing**

With 10 LLM calls, pin 1–2 in the arm UI. The Nth `kind=llm` resolve maps to the Nth LLM tape entry. Disabled slots advance the cursor without stubbing so later pinned calls stay aligned.

---

# 8. Determinism boundaries

| Deterministic | Not deterministic |
| ------------- | ----------------- |
| Tool / MCP return values from the tape | Unwrapped provider SDK calls |
| Pinned LLM `content` from recorded responses | Unpinned LLM calls (live) |
| Per-key output order for repeated calls | Global tool-call order if the live LLM reorders tools |
| | Timing (no recorded delays unless added later) |

**Demos**

- Mode A: `examples/basic-agent/replay_run.py`
- Mode B selective: `examples/basic-agent/replay_mode_b_run.py`
