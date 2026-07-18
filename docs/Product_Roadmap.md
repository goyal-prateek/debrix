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
> - [Replay Design](./Replay_Design.md) — Deterministic Replay Mode A (tool tape)
> - [IDE MCP Setup](./IDE_MCP_Setup.md) — Cursor · Claude · Codex plugins + MCP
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
        │  OTLP HTTP → localhost:17418
        ▼
[ Debrix macOS App — Tauri ]
  ├── OTel receiver
  ├── SQLite trace store
  ├── Trace waterfall UI
  ├── Tool Mocker (local + MCP interception)
  ├── Replay + Failure-to-Eval
  └── Local MCP Server
        ├── Cursor plugin (MCP + bundled skills)
        ├── MCP config → Claude Code / Codex / Copilot / others
        └── Portable skill files → Claude / Codex / etc. (until their plugins ship)
```

**IDE distribution (three artifacts):**

1. **Cursor plugin** — one-click MCP + skills (preferred Cursor path)
2. **MCP server** — runtime contract from the desktop app (all IDEs)
3. **Portable skill files** — same Debrix debug workflow for Claude, Codex, etc., until native plugins for those hosts exist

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

1. **Multi-repo workspace** (current)
  - `debrix-app/` — Tauri desktop (proprietary) + docs + examples
  - `debrix-sdk/` — open-source Python SDK → PyPI
  - `debrix-plugin/` — Cursor / Claude / Codex plugin → Marketplace
2. **Semantic model (shared contract)** — see [Semantic Model](./Semantic_Model.md)
  Define span kinds and attribute keys once (align with [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md)):
  - `agent`, `llm`, `tool`, `mcp`, `memory`, `evaluation`, `human`, `custom`
  - Attributes for messages, status, errors, replay/eval metadata
3. **OTLP contract** — see [OTLP Contract](./OTLP_Contract.md)
  App listens on `17418`; SDK exports OTLP/HTTP. Confirm with a tiny raw OTel script before UI work.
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
| OTLP export to `localhost:17418` | Default local exporter when Debrix is running                                           |
| Payload upload `/v1/payloads`   | Full conversation bodies for Observe / IDE / Failure-to-Eval (not required for Replay)  |
| Memory tab (desktop)            | Disk usage total → agent → conversation; delete / truncate payloads                     |


**Explicitly defer**

- Framework adapters (LangChain, CrewAI, …)
- Provider wrapper SDKs (`from debrix import Anthropic`)
- Deep OpenInference packaging (document “compatible”; optional thin helper later in Phase 1B)



### 1B. Desktop — Ingest + Trace Waterfall

1. Embed / run OTLP HTTP receiver on `:17418`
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



# Phase 2 — IDE MCP + Cursor Plugin (Week 5–8)  ★ first closed-loop wow

**Status:** ✅ Complete (Cursor Marketplace submission: use public [debrix-plugin](https://github.com/goyal-prateek/debrix-plugin))

**Goal:** IDEs connect to Debrix and can debug from failed / filtered traces — with skills that teach the debugging workflow, not just raw tools.

This is the highest-leverage differentiator after Observe ([Architecture §2.5](./Architecture_Agent_Observability_v2.md), [Vision: IDE-native debugging](./Product_Vision_Evolution.md)).

**Release packaging (locked):**

| Artifact | What it is | Who it’s for |
| -------- | ---------- | ------------ |
| **1. IDE plugins** | Public [debrix-plugin](https://github.com/goyal-prateek/debrix-plugin) (`.cursor-plugin` / `.claude-plugin` / `.codex-plugin` + skills) | Cursor, Claude Code, Codex |
| **2. MCP server** | Local HTTP runtime from Debrix Desktop (`:17419`) | All hosts |
| **3. Portable skills** | Same files under `debrix-plugin/skills/` | Fallback without full plugin |

Skills matter because tool schemas alone do not teach Debrix’s Observe → diagnose → patch loop. Skill copies live only inside the plugin package (`debrix-debug`, `debrix-instrument`).

### Steps

1. **Expose a local MCP server from the Tauri app** (stdio and/or local HTTP — pick one happy path; document it).
2. **MCP tools (required set)** — inspired by Logfire MCP’s query model (targeted fetch + SQL escape hatch + schema handbook). The IDE agent must be able to pull traces by **agent name**, **time period**, **trace id**, **span name**, **status/error**, and **ad-hoc SQL** — not only “latest failure.”

  **Convenience / targeted fetch**
  - `list_traces` — recent runs with filters: `agent_name`, `status` (ok/error), `start_timestamp` / `end_timestamp` (ISO 8601), optional text query; returns id, agent, status, summary, duration, timestamp
  - `get_trace` — full tree + span details by `trace_id`
  - `get_latest_failed_trace` — convenience for “what just broke?” (optional `agent_name` + time window)
  - `find_spans` — filter spans by `span_name`, `agent_name`, `trace_id`, span kind (`agent`/`llm`/`tool`/…), status/error, and time range; returns matching spans with parent/trace context
  - `get_span_messages` — system/user/assistant/tool payloads for a span (by `span_id` or `trace_id` + span selector)
  - `get_trace_link` — deep-link / open hint into the Debrix UI for a `trace_id` (same role as Logfire’s `project_logfire_link`)

  **SQL escape hatch** (Logfire `query_schema_reference` + `query_run` pattern)
  - `query_schema` — return the local SQLite schema + short query handbook (tables/columns for traces, spans, attributes, events, payloads; efficient filters; `LIMIT` guidance). Agents **must** call this before ad-hoc SQL.
  - `query` — read-only SQL `SELECT` against the local store, with server-applied `start_timestamp` / `end_timestamp` window and a hard `LIMIT`. Use when structured tools are not enough (joins, custom aggregations, attribute JSON lookups).

  **Shared filter conventions** (apply across list/find/query tools)
  - Time: ISO 8601 `start_timestamp` / `end_timestamp`; default a short recent window (e.g. last 30–60 minutes) so unbounded history is never the default
  - Efficient keys: `trace_id`, `agent_name`, `span_name`, status/error — prefer these over full-table scans
  - Always cap result size; never return unbounded payloads over MCP

3. **Ship all three install surfaces**

  **A. MCP server** (artifact #2 — foundation)  
  Already defined in step 1–2; document one happy path + copy-paste config snippets per host.

  **B. IDE plugins** (artifact #1 — Cursor / Claude Code / Codex)

  Shared package ([debrix-plugin](https://github.com/goyal-prateek/debrix-plugin)):

  ```text
  .cursor-plugin/plugin.json
  .claude-plugin/plugin.json + marketplace.json
  .codex-plugin/plugin.json
  mcp.json / .mcp.json     # → http://127.0.0.1:17419/mcp
  skills/
  ├── debrix-debug/SKILL.md
  └── debrix-instrument/SKILL.md
  ```

  Local Codex marketplace (app repo): `.agents/plugins/marketplace.json` → `../debrix-plugin`.

  **C. Portable skills** (artifact #3 — same files, optional copy)

  Point hosts at `debrix-plugin/skills/` (or `cp -R` into a user skills dir).

  **Shared skill content**
  - `debrix-debug`: when to invoke Debrix; preferred MCP tool order; filter conventions; diagnose → patch
  - `debrix-instrument`: `pip install debrix`, `configure` / `force_flush`, `trace_agent` / `trace_tool` / `trace_span`, opt-in `record_messages` / `record_response`, capture modes, example patterns
  - Debrix semantic model cheat sheet (span kinds, agent name, messages vs attributes)

  **Install UX (priority order)**
  1. Cursor → one-click MCP deeplink and/or [debrix-plugin](https://github.com/goyal-prateek/debrix-plugin) / Marketplace
  2. Claude Code → marketplace add `goyal-prateek/debrix-plugin` + install
  3. Codex → install from debrix-plugin marketplace
  4. Fallback → paste MCP config (+ optional portable skill)
  5. Prerequisite: Debrix desktop running (`:17419`)

4. **App UX**
  - “IDE connection” panel: Add to Cursor · Cursor / Claude / Codex plugin commands · MCP paste
  - Status for local MCP; Mark runs as failed (auto from error status + manual)
5. **Demo script for portfolio**
  - Fail an agent on a bad prompt / hallucinated tool arg
  - In Cursor (with plugin): “Read the latest failed Debrix trace, explain the failure, suggest a prompt/code fix”
  - Second prompt: “Find recent errors for agent X in the last hour / by span name / via SQL” to show the richer fetch surface
  - Show suggested patch in the IDE

**Exit criteria**

- Screen recording: fail → ask Cursor → useful diagnosis grounded in real trace data
- Cursor can also fetch by agent name, time window, trace id, span name, and (when needed) SQL
- Cursor plugin path works for demo (skills load; MCP connects while Debrix is running)
- Claude Code and Codex plugin manifests + install docs ship in-repo
- README: 5-minute setup covering Cursor deeplink · all three plugins · MCP paste

**Pro hook (light)**  
Free: last N traces readable via MCP + basic filters. Future Pro: longer retention / higher query limits / richer SQL — implement as limit constants, not a full billing system yet.

---



# Phase 3 — Tool Mocker (Local + MCP) (Week 8–11)

**Status:** ✅ Complete

**Goal:** Safely simulate local-tool and MCP edge cases from the desktop UI without hitting real implementations or live servers.

Per [Architecture §2.2](./Architecture_Agent_Observability_v2.md) and [Tool Mocker Design](./Tool_Mocker_Design.md).

### Steps

1. **Define interception model** (unified rule engine)
  - Local tools (codebase functions via `@trace_tool`) and MCP tools (via Debrix-aware client)
  - Mock rules: fixed response, delay, error/timeout, partial failure
  - Optional **argument subset matchers** (most-specific wins; `{}` = wildcard)
2. **SDK / runtime hooks**
  - **Local first:** mock check inside `@trace_tool` (decorator is the interceptor)
  - **MCP:** `MockableClient` (or equivalent) in SDK + example; full transparent proxy can wait
3. **Desktop UI** (“Tool Mocks” panel)
  - Per-tool mock toggle (local + MCP)
  - Edit mock payload / error type / match args
  - See which calls were mocked on the waterfall (badge on span)
4. **Demo**
  - Mock local tool or MCP/DB timeout → agent retry/fallback visible in waterfall → IDE can explain behavior
  - Scripts: `examples/basic-agent/mock_chaos_run.py`, `examples/mcp-mock-demo/`

**Exit criteria**

- Toggle mock → next agent run hits mock → span marked mocked
- Portfolio story: “chaos testing for agent tools, locally”

> **Note:** IDE MCP (Phase 2) is a different direction—Debrix exposing traces to Cursor. Tool Mocker intercepts the *agent’s* tool calls. See [Tool Mocker Design §1](./Tool_Mocker_Design.md).

---



# Phase 4 — Deterministic Replay (Week 11–14)

**Status:** ✅ Complete (Mode A + Mode B selective LLM stub)

**Goal:** Replay a historical trace’s tool I/O sequence into a local agent run to reproduce bugs.

Per [Architecture §2.4](./Architecture_Agent_Observability_v2.md), [Replay Design](./Replay_Design.md), and Vision moat #2.

### Steps

1. **Capture replay metadata on tool/MCP spans** (inputs, outputs, `sequence_index`, timestamps) ✅
2. **Replay session model** in SQLite (source trace id, mode, tape, cursor, results) ✅
3. **Replay runner** (app-orchestrated via `/mocks/resolve`) ✅
  - Feed recorded tool outputs back instead of live tools
  - **A:** replay tools only; LLM still live ✅
  - **B (4.1 / Pro surface):** stub LLM via `debrix.llm.complete` with selective pin checklist ✅
4. **UI:** “Replay” → mode picker → optional LLM pin list → status → result run ✅
5. **Demos:** `replay_run.py` (A), `replay_mode_b_run.py` (B) ✅

**Exit criteria**

- Reproduce a flaky tool-result bug with Replay A ✅
- Pin a subset of LLM calls in Mode B; unpinned stay live; later pins stay aligned ✅
- Clear docs on what is/isn’t deterministic ✅ ([Replay Design](./Replay_Design.md))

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
| Full MCP fetch tools (filtered list/find + SQL) with result/history caps | Higher MCP query limits / longer SQL lookback |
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
| M0 Foundation      | ✅      | Tauri + SQLite + OTLP ingest         | “Span in DB”                 |
| M1 Observe         | ✅      | SDK + waterfall + example            | “See the agent tree”         |
| M2 IDE MCP         | ✅      | MCP + Cursor/Claude/Codex plugins    | “IDE fixes from the trace”   |
| M3 Tool Mocker     | ✅      | Mock local + MCP tool failures in UI | “Chaos test tools locally”   |
| M4 Replay          | ✅      | Tool + selective LLM replay          | “Reproduce the bug”          |
| M5 Failure-to-Eval | ⬜      | Eval export + smoke runner           | “Never regress this failure” |
| M6 Early access    | ⬜      | PyPI SDK + macOS binary + docs       | “Developers can try it”      |
| M7 Pro skeleton    | ⬜      | Limits + paywall modal               | “Path to revenue”            |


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
| [Replay Design](./Replay_Design.md)                                          | Deterministic Replay Mode A (tool tape)    |
| [IDE MCP Setup](./IDE_MCP_Setup.md)                                          | Cursor · Claude · Codex plugins + MCP      |


