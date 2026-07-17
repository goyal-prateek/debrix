# Debrix Product Roadmap

**Positioning:** AI Agent DevTools / Debugger (local-first), not another observability dashboard.

**Working decisions (locked for this roadmap):**


| Decision                            | Choice                                                            |
| ----------------------------------- | ----------------------------------------------------------------- |
| Near-term goal                      | Portfolio-quality demo, then open for early developers            |
| Monetization                        | Path to purchase / subscription (modal + Pro features later)      |
| Desktop                             | Tauri (Rust) + React UI                                           |
| Platforms                           | macOS only for v1                                                 |
| Closed-loop priority (after traces) | IDE MCP → Tool Mocker → Deterministic Replay → Failure-to-Eval    |
| Licensing                           | **SDK open source**; **desktop app proprietary** (or delayed OSS) |
| Product name                        | Debrix                                                            |


> **Doc map** (all under `docs/`)
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — MVP feature definitions and system shape
> - [Product Vision Evolution](./Product_Vision_Evolution.md) — DevTools positioning, debugging loop, moats
> - [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) — instrumentation layers
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — local + MCP tool interception and mock rules
> - **This doc** — what to build, in what order, and why

---



# North Star

Debrix should answer more than “what happened?”:

- Why did it fail?
- Can my IDE read the failure and help patch it?
- Can I safely mock MCP edge cases?
- Can I replay the same tool sequence?
- Can I turn a failure into a regression eval?

The **trace waterfall is table stakes**. Differentiation is the **inner-loop debugging workflow** (Observe → IDE assist → Mock → Replay → Eval), delivered as a macOS Tauri app + Python SDK.

---



# Product Shape (End State)

```text
[ Developer's Python Agent ]
  debrix SDK: @trace_agent / @trace_tool / record_messages
  (+ optional OpenInference instrumentors)
        │  OTLP HTTP → localhost:4318
        ▼
[ Debrix macOS App — Tauri ]
  ├── OTel receiver
  ├── SQLite trace store
  ├── Trace waterfall UI
  ├── Tool Mocker (local + MCP interception)
  ├── Replay + Failure-to-Eval
  └── Local MCP Server  ──► Cursor / Claude Code / Copilot
```

**Licensing split:**

- `debrix` Python package → public, easy `pip install`, drives adoption
- Debrix Desktop → binary distribution; free tier for demo/portfolio; Pro unlocks via purchase/subscription later

---



# Guiding Build Principles

1. **Ship a vertical slice early** — one sample agent → traces in UI → IDE can read latest failure. Portfolio value starts here.
2. **SDK owns structure; payloads are opt-in** — decorators for the tree; `record_messages` / OpenInference for prompts.
3. **Do not build wrapper SDKs or many framework adapters in early phases** — high maintenance, low portfolio ROI.
4. **macOS + Tauri only** — avoid cross-platform tax until product proof.
5. **Keep Pro hooks thin at first** — feature flags / limits in the app so a subscription modal can land without a rewrite.

---



# Phase 0 — Foundation (Week 0–2)

**Status:** ✅ Complete

**Goal:** Repo, contracts, and empty shells so Phase 1 is not blocked on tooling.

### Steps

1. **Monorepo layout** (suggested)
  - `packages/sdk-python/` — open-source Debrix SDK
  - `apps/desktop/` — Tauri + React (proprietary)
  - `examples/basic-agent/` — demo agent used in all phases
  - `docs/` — keep / link workspace markdown specs
2. **Semantic model (shared contract)** — see [Semantic Model](./Semantic_Model.md)
  Define span kinds and attribute keys once (align with [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md)):
  - `agent`, `llm`, `tool`, `mcp`, `memory`, `evaluation`, `human`, `custom`
  - Attributes for messages, status, errors, replay/eval metadata
3. **OTLP contract** — see [OTLP Contract](./OTLP_Contract.md)
  App listens on `4318`; SDK exports OTLP/HTTP. Confirm with a tiny raw OTel script before UI work.
4. **Tauri app skeleton**
  Window, local SQLite schema (traces, spans, attributes, events), ingest stub (OTLP → DB + table dump).
5. **Packaging intent**
  - SDK: PyPI-ready (`debrix`)
  - App: local `.dmg` / notarization path noted for later (not required in Phase 0)

**Exit criteria**

- Empty app launches on macOS
- SQLite migrations run
- A hello-world OTLP span lands in the DB (even if UI is a table dump)

---



# Phase 1 — Observe (Week 2–5)

**Status:** ✅ Complete

**Goal:** Credible “Chrome DevTools for agents” demo: instrumented agent → waterfall → inspect prompts when recorded.

### 1A. Python SDK (OSS) — Instrumentation Core

Build first:


| API                             | Purpose                                                                                 |
| ------------------------------- | --------------------------------------------------------------------------------------- |
| `trace_agent`                   | Agent boundary span                                                                     |
| `trace_tool`                    | Tool call span                                                                          |
| `trace_span`                    | Generic / LLM / custom spans                                                            |
| Context propagation             | Nested spans under current agent                                                        |
| `span.record_messages(...)`     | Opt-in system + user + tool messages (full body → blob; span gets preview + `blob_ref`) |
| `span.record_response(...)`     | Opt-in model output / tokens if available (same blob model)                             |
| OTLP export to `localhost:4318` | Default local exporter when Debrix is running                                           |
| Payload upload `/v1/payloads`   | Full conversation bodies for Observe / IDE / Failure-to-Eval (not required for Replay)  |
| Memory tab (desktop)            | Disk usage total → agent → conversation; delete / truncate payloads                     |


**Explicitly defer**

- Framework adapters (LangChain, CrewAI, …)
- Provider wrapper SDKs (`from debrix import Anthropic`)
- Deep OpenInference packaging (document “compatible”; optional thin helper later in Phase 1B)



### 1B. Desktop — Ingest + Trace Waterfall

1. Embed / run OTLP HTTP receiver on `:4318`
2. Persist traces/spans to SQLite
3. Trace list (recent runs, status, duration)
4. Waterfall: nested hierarchy, click span → detail panel (attributes, messages, errors)
5. Basic filters: by agent name, time range



### 1C. Example Agent

One polished `examples/basic-agent` that:

- Uses `@trace_agent` / `@trace_tool`
- Calls an LLM with `record_messages` at one shared `complete()` helper
- Fails on purpose in a second script path (for Phase 2 MCP demo)

**Exit criteria**

- Demo script: run agent → open Debrix → see full tree + recorded prompts
- Portfolio narrative works: “local OTel collector + agent-aware waterfall, no Docker”

---



# Phase 2 — IDE MCP Server (Week 5–8)  ★ first closed-loop wow

**Status:** ⬜ Not started

**Goal:** Cursor (or Claude Code) connects to Debrix and can debug from the latest failed trace.

This is the highest-leverage differentiator after Observe ([Architecture §2.5](./Architecture_Agent_Observability_v2.md), [Vision: IDE-native debugging](./Product_Vision_Evolution.md)).

### Steps

1. **Expose a local MCP server from the Tauri app** (stdio and/or local HTTP — pick what Cursor setup docs favor; document one happy path).
2. **MCP tools (minimum set)**
  - `list_recent_traces` — id, status, summary, timestamp
  - `get_trace` — full tree + span details
  - `get_latest_failed_trace` — convenience for “what just broke?”
  - `get_span_messages` — system/user/assistant/tool payloads for a span
  - `search_traces` — simple text/error search (optional if timeboxed)
3. **App UX**
  - “MCP connection” panel: status, endpoint/command, copy-paste Cursor MCP config JSON
  - Mark runs as failed (auto from error status + manual)
4. **Demo script for portfolio**
  - Fail an agent on a bad prompt / hallucinated tool arg
  - In Cursor: “Read the latest failed Debrix trace, explain the failure, suggest a prompt/code fix”
  - Show suggested patch in the IDE

**Exit criteria**

- Screen recording: fail → ask Cursor → useful diagnosis grounded in real trace data
- README: 5-minute setup (install SDK, run app, paste MCP config)

**Pro hook (light)**  
Free: last N traces readable via MCP. Future Pro: unlimited history / richer tools — implement as a limit constant, not a full billing system yet.

---



# Phase 3 — Tool Mocker (Local + MCP) (Week 8–11)

**Status:** ⬜ Not started

**Goal:** Safely simulate local-tool and MCP edge cases from the desktop UI without hitting real implementations or live servers.

Per [Architecture §2.2](./Architecture_Agent_Observability_v2.md) and [Tool Mocker Design](./Tool_Mocker_Design.md).

### Steps

1. **Define interception model** (unified rule engine)
  - Local tools (codebase functions via `@trace_tool`) and MCP tools (via Debrix-aware client)
  - Mock rules: fixed response, delay, error/timeout, partial failure
2. **SDK / runtime hooks**
  - **Local first:** mock check inside `@trace_tool` (decorator is the interceptor)
  - **MCP:** `MockableClient` (or equivalent) in SDK + example; full transparent proxy can wait
3. **Desktop UI** (“Tool Mocks” panel)
  - Per-tool mock toggle (local + MCP)
  - Edit mock payload / error type
  - See which calls were mocked on the waterfall (badge on span)
4. **Demo**
  - Mock local tool or MCP/DB timeout → agent retry/fallback visible in waterfall → IDE can explain behavior

**Exit criteria**

- Toggle mock → next agent run hits mock → span marked mocked
- Portfolio story: “chaos testing for agent tools, locally”

> **Note:** IDE MCP (Phase 2) is a different direction—Debrix exposing traces to Cursor. Tool Mocker intercepts the *agent’s* tool calls. See [Tool Mocker Design §1](./Tool_Mocker_Design.md).

---



# Phase 4 — Deterministic Replay (Week 11–14)

**Status:** ⬜ Not started

**Goal:** Replay a historical trace’s tool I/O sequence into a local agent run to reproduce bugs.

Per [Architecture §2.4](./Architecture_Agent_Observability_v2.md) and Vision moat #2.

### Steps

1. **Capture replay metadata on tool/MCP spans** (inputs, outputs, ordering, timestamps)
2. **Replay session model** in SQLite (source trace id, mode, results)
3. **Replay runner** (SDK-side or app-orchestrated script)
  - Feed recorded tool outputs back instead of live tools (record/replay stub)
  - LLM calls: v1 options (pick one and document)
    - **A (simpler):** replay tools only; LLM still live (good enough for many tool bugs)
    - **B (stronger):** also stub LLM responses from trace (true determinism; more work)
  - Recommend **A for Phase 4**, **B as Phase 4.1 / Pro**
4. **UI:** “Replay” on a trace → status → link to new run → diff summary (same/different errors)

**Exit criteria**

- Reproduce a flaky tool-ordering bug with Replay A
- Clear docs on what is/isn’t deterministic in v1

---



# Phase 5 — Failure-to-Eval (Week 14–16)

**Status:** ⬜ Not started

**Goal:** One click from a failed trace → `agent_evals.json` (or workspace eval case) for regression.

Per [Architecture §2.3](./Architecture_Agent_Observability_v2.md).

### Steps

1. Extract from failed trace: system prompt(s), user payload, tools schema/list, expected failure notes
2. Write local artifact (`agent_evals.json` / cases directory)
3. UI: “Save as eval” on failed trace
4. Minimal runner stub in SDK/examples: load case → run → pass/fail smoke
5. Optional: MCP tool `create_eval_from_trace` so Cursor can do it too

**Exit criteria**

- Fail → one click → eval file → re-run fails/passes predictably after a prompt fix

---



# Phase 6 — Portfolio Polish + Early Developer Access (Week 16–18)

**Status:** ⬜ Not started · early alpha SDK publish can pull forward after Phase 1

**Goal:** Something you’d show publicly and let a small set of developers install.

### Steps

1. **Onboarding**
  - Install Debrix.app
  - `pip install debrix`
  - 5-minute quickstart + Cursor MCP snippet
2. **Design polish** on waterfall + MCP connection surfaces (portfolio bar)
3. **Stability**
  - Large-trace performance basics
  - Clear errors when app isn’t running / port busy
4. **Distribution**
  - Signed macOS build if possible; otherwise documented unsigned/dev build path
5. **OSS SDK publish** to PyPI (even as `0.x`)
6. **Landing / README** positioned as **AI Agent Debugger**, not “observability platform”
7. **Feedback channel** (GitHub Discussions on SDK repo, or form)

**Exit criteria**

- Public demo video + SDK on PyPI + waitlist or “request access” for desktop binary

---



# Phase 7 — Commercialization Skeleton (after early users)

**Status:** ⬜ Not started

Aligns with [Product Vision Evolution](./Product_Vision_Evolution.md) Phases 2–4, adjusted for **SDK OSS / app proprietary**.

### 7A. Free vs Pro (desktop)

Suggested split (adjust with feedback):


| Free (portfolio / hobby) | Pro (subscription)                     |
| ------------------------ | -------------------------------------- |
| Recent traces (capped)   | Unlimited / longer retention           |
| Basic MCP tools          | Full MCP toolset + search              |
| Tool-only replay         | Advanced replay (incl. LLM stub)       |
| Manual failure-to-eval   | Batch evals, prompt diff, comparisons  |
| Community support        | Priority / richer AI debugging assists |




### 7B. Implementation order for monetization

1. Entitlement checks + feature flags in Tauri (no payment yet)
2. Purchase / subscription modal UI (StoreKit, Lemon Squeezy, Stripe checkout — pick one macOS-friendly path)
3. License unlock online; graceful offline grace period
4. Analytics for funnel (install → connected MCP → Pro view) — privacy-preserving



### 7C. Later (Team / Enterprise) — do not build now

- Cloud sync, shared traces, org analytics, governance  
- Only after Pro retention is proven

---



# Parallel Track — SDK Integration Layer (when to pull forward)

Do **not** block Phases 1–5 on these. Pull forward only if early developers demand it:


| Integration                                                          | When                                                            |
| -------------------------------------------------------------------- | --------------------------------------------------------------- |
| OpenInference “one-liner” helper docs + tested Anthropic/OpenAI path | After Phase 1, before public PyPI if easy                       |
| First framework adapter (likely LangChain callbacks)                 | After Phase 6, if users ask                                     |
| Provider wrapper SDKs                                                | Only if DX complaints dominate; treat as optional Pro SDK sugar |
| Manual `record_llm_*` low-level API                                  | Thin aliases over `record_messages` — anytime as escape hatch   |


---



# Suggested Milestone Checklist

Use this as the executive view:


| Milestone          | Status | Delivers                             | Demo line                    |
| ------------------ | ------ | ------------------------------------ | ---------------------------- |
| M0 Foundation      | ✅     | Tauri + SQLite + OTLP ingest         | “Span in DB”                 |
| M1 Observe         | ✅     | SDK + waterfall + example            | “See the agent tree”         |
| M2 IDE MCP         | ⬜     | MCP server + Cursor flow             | “IDE fixes from the trace”   |
| M3 Tool Mocker     | ⬜     | Mock local + MCP tool failures in UI | “Chaos test tools locally”   |
| M4 Replay          | ⬜     | Tool-sequence replay                 | “Reproduce the bug”          |
| M5 Failure-to-Eval | ⬜     | Eval export + smoke runner           | “Never regress this failure” |
| M6 Early access    | ⬜     | PyPI SDK + macOS binary + docs       | “Developers can try it”      |
| M7 Pro skeleton    | ⬜     | Limits + paywall modal               | “Path to revenue”            |


---



# Risks & Mitigations


| Risk                             | Mitigation                                                                   |
| -------------------------------- | ---------------------------------------------------------------------------- |
| Replay over-scoped               | Ship tool-only replay first; LLM stub later                                  |
| Tool mocker needs invasive hooks | Local: `@trace_tool` hook; MCP: Debrix-aware client in examples; proxy later |
| Tauri + OTLP + MCP complexity    | Vertical slices per phase; don’t parallelize all features                    |
| Observability commodity trap     | Market every milestone as Debugger / DevTools, lead with IDE MCP             |
| OSS app pressure                 | Keep SDK generous; app is the product surface for Pro                        |
| Message capture gaps             | Teach shared `complete()` + `record_messages`; OpenInference as upgrade      |


---



# What “Done” Looks Like for the Final Product (v1)

A macOS Debrix app + OSS Python SDK where a developer can:

1. Instrument an agent with decorators and optional message recording
2. Watch a nested waterfall locally (no Docker)
3. Connect Cursor via MCP and debug failures in-editor
4. Mock local and MCP tool failures from the UI
5. Replay tool sequences to reproduce bugs
6. Export failures to eval cases
7. Hit a clear Free → Pro upgrade path when they outgrow limits

That is the full Architecture V2 MVP loop, sequenced for portfolio impact first and developer adoption second, with commercialization prepared but not blocking the demo.

---



# Related Documents


| Document                                                                     | Role                                       |
| ---------------------------------------------------------------------------- | ------------------------------------------ |
| [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) | Feature definitions this roadmap sequences |
| [Product Vision Evolution](./Product_Vision_Evolution.md)                    | Positioning, debugging loop, long-term GTM |
| [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md)      | What the OSS SDK ships vs defers           |
| [Tool Mocker Design](./Tool_Mocker_Design.md)                                | How local + MCP tool mocking works         |


