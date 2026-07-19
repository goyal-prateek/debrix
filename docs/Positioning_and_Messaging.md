# Debrix — Positioning & Messaging

**Audience:** Social media, content, GTM, partnerships, anyone explaining Debrix without reading engineering specs.

**One-line identity (lock this):**

> **Debrix is the interactive debugger for AI agents.**

Every post, demo, and feature announcement should reinforce that identity.

---

## What Debrix is

A **local-first macOS app + open-source Python SDK** that helps developers go from a broken agent run to a verified fix — inspect the execution graph, mock tools, replay history, and hand failures to their IDE coding agent via MCP.

Think:

| World they know | Role | Debrix analogy |
| --------------- | ---- | -------------- |
| Datadog / New Relic | Monitoring | Not us |
| Sentry | Error tracking | Adjacent — we care about failures, but we don’t stop at the stack |
| VS Code / Chrome DevTools | Debugging | **This is us** |

Debrix owns the **debugging workflow**, not the monitoring dashboard.

---

## What Debrix is not

Say this clearly when people compare us to Laminar, LangSmith, Langfuse, Helicone, etc.:

| We are not… | Because… |
| ----------- | -------- |
| An **AI observability platform** | Trace dashboards are table stakes; the market is crowded |
| A **production log / APM product** | We do not ingest, search, or alert on always-on prod traffic |
| A **hosted eval SaaS first** | Eval export is a step in the local debug loop, not the whole product |
| A **replacement for provider SDKs** | We sit beside Anthropic/OpenAI/etc.; we don’t wrap every API |

**Production (when we add it):** one-way **import / sync of failed traces** into the local debugger — so you can debug a real failure on your laptop. Mock and replay stay local-only.

---

## Core message

### Primary

> **From production failure to verified fix in minutes.**

(Today the loop already works for **local** failures. Production import is the destination narrative — see [Product Overview](./Product_Overview.md).)

### Supporting lines (pick one per channel)

- Inspect the full agent execution graph — prompts, tools, MCP, errors.
- Mock tools and chaos-test edge cases without hitting live servers.
- Replay a historical run so the bug stops being a heisenbug.
- Connect Cursor / Claude / Codex via MCP so the IDE can read the failure and help patch it.
- Turn a failure into a regression eval so it doesn’t come back.

### Anti-message (avoid)

- “AI observability for teams”
- “Monitor your agents in production”
- “Another LangSmith / Laminar alternative with prettier charts”
- Feature laundry lists without the debug-loop story

---

## Competitive framing

Others evaluate or monitor an **execution trace** (user input → spans → LLM I/O → tools → metadata → final answer). That is necessary infrastructure. Debrix assumes traces exist and asks a different question:

> Can you **interactively debug** this agent the way you’d debug ordinary code?

| Competitor type | They win on… | We win on… |
| --------------- | ------------ | ---------- |
| Observability / tracing SaaS | Scale, dashboards, prod monitoring, org analytics | Local inner loop, mock, replay, IDE MCP |
| Eval platforms | Datasets, judges, CI scoreboards | Failure → eval as one step of **fix verification** |
| IDE agents alone | Code edits | Grounding those edits in a real Debrix trace |

**Do not** trash competitors by name in brand channels. Frame the category gap: **monitoring vs debugging**.

---

## Features to talk about (by readiness)

### Ship / demo now (safe for public content)

| Feature | User-facing name | One-sentence pitch |
| ------- | ---------------- | ------------------ |
| Trace waterfall | **Observe** | See the nested agent run: tools, LLMs, errors, recorded messages. |
| IDE connection | **IDE MCP** | Cursor / Claude / Codex can query failures and suggest patches from the real trace. |
| Tool mocks | **Tool Mocker** | Simulate timeouts, errors, and fixed responses for local + MCP tools. |
| Deterministic replay | **Replay** | Re-run with recorded tool (and optional LLM) outputs to reproduce bugs. |
| Mark failed | **Mark failed** | Flag runs so the IDE can find them quickly. |

Public copy for replay modes: **“tools only”** / **“tools + LLM stubs”** — not internal Mode A/B jargon.

### Next to build (tease carefully; don’t over-promise dates)

| Feature | Pitch |
| ------- | ----- |
| **Failure-to-Eval** | One click from a failed trace → regression case. |
| **Interactive / span-level replay** | Edit a span (tool output, prompt, model), then replay downstream live. |
| **Failed production-trace import** | Pull a bad prod run into Debrix; debug it locally. |

### Later narrative (vision, not commitments)

- Git-style trace diffs  
- Root-cause / failure clustering  
- AI-assisted debugging beyond “IDE reads MCP”  
- Trace patches / export a verified fix  

---

## The story arc (use in videos & posts)

```text
Agent fails
    → See the execution graph (Observe)
    → Ask the IDE what broke (MCP)
    → Mock the flaky tool (Tool Mocker)
    → Replay until it reproduces (Replay)
    → Save as eval so it never regresses
    → (Soon) Import the same failure from production
```

**Hero demo script:** Fail an agent on purpose → open Debrix waterfall → in Cursor: “Read the latest failed Debrix trace and suggest a fix” → show mock or replay → close with “debugger for agents, not another dashboard.”

---

## Audience & channels

| Audience | Care about | Emphasize |
| -------- | ---------- | --------- |
| Solo / indie agent builders | Speed, local, no Docker | 5-minute setup, macOS app, `pip install debrix` |
| AI engineers at startups | Repro + IDE loop | MCP + mock + replay |
| Content / Twitter / LinkedIn | Sharp category claim | “Interactive debugger for AI agents” |
| Investors / advisors | Moat vs commodity OTel UIs | Workflow lock-in: mock → replay → eval → IDE |

---

## Product facts (accurate, public-safe)

- **Platforms (v1):** macOS  
- **SDK:** Python, open source (`pip install debrix`)  
- **Desktop:** Debrix app (local OTLP on port `17418`, MCP on `17419`)  
- **IDEs:** Cursor, Claude Code, Codex plugins + portable skills  
- **Licensing direction:** SDK open; desktop is the product surface (Free → Pro later)

Do **not** put private paths, storage layouts, or unreleased pricing into public posts. Prefer SDK README + Debrix UI copy for install details.

---

## Voice

- Direct, engineer-respectful, specific.  
- Prefer verbs: inspect, mock, replay, verify.  
- Short analogies over buzzwords.  
- Confident category ownership without fake “#1 platform” claims.

---

## Related docs

| Doc | Use when… |
| --- | --------- |
| [Product Overview](./Product_Overview.md) | Full idea, workflow, and direction |
| [Product Roadmap](./Product_Roadmap.md) | What’s built vs next phases |
| [Product Vision Evolution](./Product_Vision_Evolution.md) | Strategy depth / moats |
| [Architecture V2](./Architecture_Agent_Observability_v2.md) | Engineering feature definitions |
