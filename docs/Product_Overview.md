# Debrix — Product Overview

**Audience:** Anyone who needs the full idea — what Debrix is, why it exists, how it works, and where we’re going. Start with [Positioning & Messaging](./Positioning_and_Messaging.md) for short copy; use this doc for depth.

---

## 1. The idea in one page

### Problem

Building AI agents is not like building a CRUD app. Failures live in a graph: prompts, tool calls, MCP servers, retrieval, retries, and model non-determinism. When something breaks, developers usually get:

- a final answer that is wrong, or  
- a stack trace that doesn’t say *which span* caused the failure  

Observability tools record the execution **trace**. That is necessary — and increasingly commoditized (OpenTelemetry, OpenInference, LangSmith-class products, Laminar, Raindrop, etc.).

What is still missing is a **debugger**: a place to inspect, mutate, mock, replay, and verify a fix the way Chrome DevTools / VS Code do for ordinary software.

### Solution

**Debrix is the interactive debugger for AI agents.**

A local macOS app + Python SDK that closes the loop:

```text
Observe  →  IDE assist (MCP)  →  Mock  →  Replay  →  Eval  →  (later) Import prod failure
```

North-star outcome:

> **From production failure to verified fix in minutes.**

Today that loop is strong for **local** failures. Production enters as **failed-trace import/sync** into the same local debugger — not as a second “monitor prod logs” product.

---

## 2. How the market actually works (context)

AI observability products do **not** “evaluate the model in the abstract.” They store and score an **execution trace**:

- User input  
- Every span in the execution graph  
- LLM prompts / outputs  
- Tool inputs / outputs  
- Retrieved documents  
- Metadata (model, latency, cost, session, git commit, …)  
- Final response  

Evaluations then come from humans, production feedback (👍/👎), rule checks, LLM-as-judge, relative A/B, and invariants — usually **without** ground truth for every intermediate span.

**Credit assignment** (which span failed?) remains hard. Debrix does not pretend to magically solve that on day one; it gives developers the **interactive tools** to probe the graph — and later, clustering / AI-assisted RCA.

---

## 3. Positioning (locked)

| Instead of | We say |
| ---------- | ------ |
| AI Observability Platform | **Interactive debugger for AI agents** |
| Another dashboard | **DevTools for the agent inner loop** |
| Monitor everything in prod | **Import failed prod traces; debug locally** |

Analogy stack: Datadog = monitoring · Sentry = errors · **Debrix = debugging**.

Full messaging guide: [Positioning & Messaging](./Positioning_and_Messaging.md).

---

## 4. Product shape

```text
[ Developer's Python Agent ]
  debrix SDK (decorators + optional message recording)
        │  OTLP HTTP → localhost:17418
        ▼
[ Debrix macOS App ]
  Observe (waterfall) · Tool Mocker · Replay · (soon) Failure-to-Eval
  Local MCP Server → Cursor / Claude / Codex plugins + skills
```

| Piece | Role |
| ----- | ---- |
| **Python SDK** (OSS) | Instrument agents; intercept tools for mock/replay |
| **Desktop app** (proprietary direction) | Collect traces, UI, mocker, replay, MCP |
| **IDE plugins / skills** (public) | Teach coding agents the Debrix debug workflow |

**Licensing:** SDK open to drive adoption; desktop is the product surface (Free → Pro later). **Platforms:** macOS only for v1.

---

## 5. Features — now and next

### Shipped (portfolio-ready vertical slice)

| Capability | What it does |
| ---------- | ------------ |
| **Observe** | Nested trace waterfall; inspect attributes, messages, errors |
| **IDE MCP** | IDE agents list/query traces, read failures, open deep links |
| **Tool Mocker** | Mock local `@trace_tool` and MCP tools (fixed response, delay, error) |
| **Replay** | Feed recorded tool outputs (and optional LLM stubs) into a new local run |
| **Mark failed** | Flag traces for the IDE “what just broke?” path |

### Next build priorities

| Priority | Capability | Why it matters |
| -------- | ---------- | -------------- |
| 1 | **Failure-to-Eval** | Failure becomes a regression case — closes the “prevent it” half of debugging |
| 2 | **Portfolio polish + early developer access** | PyPI SDK, macOS binary, onboarding, public narrative |
| 3 | **Interactive / span-level replay** | Edit a span → replay or go live downstream — the research-backed differentiator |
| 4 | **Commercialization skeleton** | Free vs Pro limits, purchase path |
| 5 | **Failed production-trace import** | Makes the north-star phrase literal without becoming prod APM |

Detail and exit criteria: [Product Roadmap](./Product_Roadmap.md).

### Interactive replay (destination capability)

Today’s replay is session-level: choose tools-only vs tools+LLM stubs, then re-run the app; Debrix serves recorded responses at decorator boundaries.

The destination is **span-level policies** — Debrix does not own the user’s execution engine; it decides per span:

- return **recorded** output  
- return **edited** output  
- execute **live**

Example:

```text
Planner    → replay
Search     → replay
Retriever  → edited (new docs)
Summarizer → live
Final      → live
```

Overrides to support over time: tool output, prompt, variables, retrieved documents, model.

If an edit **diverges** control flow (original Tool A→B, edited path calls Tool C), stop matching future recorded spans and switch to live. That is expected, not a bug.

### Instrumentation philosophy (SDK)

| Level | Mechanism | Owns |
| ----- | --------- | ---- |
| 1 | `debrix.instrument()` (future zero-config) | Auto-wrap supported SDKs |
| 2 | Context managers | Trace boundary, replay session, policy |
| 3 | Decorators (`@trace_tool`, etc.) | Interception, stub, inject, override |
| Alt | `debrix.wrap(client)` | Provider / MCP / HTTP clients |

Decorators own the call boundary; context managers own session/policy. Monkey-patching is last resort. See [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md).

---

## 6. Ideal end-to-end workflow

1. **Import** a failed production trace *(destination)* — or capture a local failure today  
2. **Inspect** the execution graph in Observe  
3. **Modify** a span / override a tool output or prompt *(interactive replay)*  
4. **Mock** tools for edge cases  
5. **Replay** downstream  
6. **Generate** an evaluation from the failure  
7. **Verify** the fix with the IDE via MCP  
8. **Export** a patch / keep the eval in CI  

That workflow is the product. Features that don’t reinforce it are distractions.

---

## 7. Where we are moving

### Near term (finish the local closed loop)

- Failure-to-Eval  
- Polish + early access (PyPI, signed/unsigned macOS path, landing as **debugger**)  
- Keep messaging disciplined: debugger, not observability  

### Medium term (deepen the debugger)

- Interactive / span-level replay + overrides + divergence handling  
- Stronger IDE-assisted debugging grounded in MCP  
- Free → Pro commercialization  

### Longer term (scale the loop, not the dashboard)

- Failed production-trace **import / sync** into local Debrix  
- Failure clustering / root-cause assists  
- Git-style trace diffs and “trace patches”  
- Team / enterprise only after Pro retention is proven  

### Explicitly not on the roadmap

- Always-on production log monitoring, search, or alerting  
- Mocking / replaying against production environments  
- Competing as the org’s primary AI observability / APM suite  

---

## 8. Moats (what to reinforce in every story)

Avoid “we collect traces.” Prefer:

1. **MCP-first IDE debugging** — coding agents grounded in real local traces  
2. **Local mock + replay sandbox** — safe, reproducible, no Docker tax  
3. **Interactive replay** — mutate the graph, then continue  
4. **Failure → eval** — verified fixes, not one-off patches  
5. **Prod failure as input** — import into the same loop  

These are harder to copy than another OTLP waterfall.

---

## 9. Success definitions

**v1 “done” for early developers**

A developer can instrument a Python agent, see the waterfall, connect an IDE via MCP, mock tools, replay a sequence, export a failure to an eval, and understand Free vs Pro limits.

**North-star “done”**

Same loop, starting from a **failed production trace**, with interactive span edits and a verified fix — without Debrix becoming their production monitoring stack.

---

## Related documents

| Doc | Role |
| --- | ---- |
| [Positioning & Messaging](./Positioning_and_Messaging.md) | Copy, analogies, feature talk-tracks |
| [Product Roadmap](./Product_Roadmap.md) | Phases, milestones, exit criteria |
| [Product Vision Evolution](./Product_Vision_Evolution.md) | Strategy history and commercialization layers |
| [Architecture V2](./Architecture_Agent_Observability_v2.md) | MVP feature definitions |
| [Replay Design](./Replay_Design.md) | Current replay implementation |
| [Tool Mocker Design](./Tool_Mocker_Design.md) | Mock interception model |
| [IDE MCP Setup](./IDE_MCP_Setup.md) | Plugin / MCP install |
