# Tool Mocker Design (Local Tools + MCP)

**Status:** Implemented (Phase 3). Product UI: **Tool Mocks**. Unified rule engine for local `@trace_tool` + `MockableClient`.

> **Doc map**
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — §2.2 feature intent
> - [Product Roadmap](./Product_Roadmap.md) — Phase 3 build order
> - [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) — `@trace_tool` and span kinds
> - **This doc** — how interception and mocking actually work

------------------------------------------------------------------------

# 1. Two Different “MCP” Roles

Debrix uses MCP in two directions. Do not conflate them.

| Role | Direction | Who it’s for | Phase |
| ---- | --------- | ------------ | ----- |
| **IDE MCP Server** | Debrix → Cursor / Claude Code / Copilot | Anyone with traces in Debrix | Phase 2 |
| **Tool Mocker** | Agent → tools (intercept / fake) | Agent builders exercising tools | Phase 3 |

- **IDE MCP** lets the coding assistant *read* failed traces and suggest patches.
- **Tool Mocker** lets the developer *simulate* tool failures and edge cases while the agent runs.

------------------------------------------------------------------------

# 2. Who Tool Mocker Is For

**In scope**

- Developers whose agent calls **local tools** (Python functions in the repo, registered with the LLM as tools).
- Developers whose agent calls **MCP servers** via an MCP client (and, in v1, via Debrix’s client wrapper).

**Out of scope for v1**

- Users who only view traces or use IDE MCP — they do not need Tool Mocker.
- Tools that never pass through Debrix instrumentation (raw functions / raw MCP clients with no Debrix hook).

**Product framing:** one **Tool Mocks** panel covering local + MCP. MCP is one backend behind the same rule engine—not a separate product surface.

------------------------------------------------------------------------

# 3. Unified Interception Model

LLMs “call tools” by name + arguments. Debrix does not mock the LLM API. It intercepts **after** the model chooses a tool and **before** (or instead of) the real implementation runs.

```text
LLM decides: call search_docs(query="...")  or  MCP tool db.query(...)
        │
        ▼
Debrix tool hook  (@trace_tool  or  MockableClient)
        │
        ├─ resolve mock rules from Debrix desktop (localhost)
        │
        ├─ MATCH? → fixed / delay / error / timeout / partial
        │            emit span with debrix.mocked=true
        │
        └─ NO MATCH? → run real local fn or live MCP server
                         emit normal tool / mcp span
```

One rule store in the desktop app; two SDK hooks that consult it.

| Kind | Typical call path | v1 hook |
| ---- | ----------------- | ------- |
| **Local tool** | Python fn in the codebase, exposed to the LLM | `@trace_tool` (decorator is the interceptor) |
| **MCP tool** | Agent MCP client → remote/local MCP server | `MockableClient` (or equivalent Debrix-aware wrapper) |

Full transparent MCP network proxy is **deferred**; start with an opt-in wrapper in the SDK + example agent.

------------------------------------------------------------------------

# 4. Mocking Local Tools

Local tools are the easier path: Debrix already owns the call site via `@trace_tool`.

```python
from debrix import trace_tool

@trace_tool  # traces always; checks Debrix mocks when the app is running
def search_docs(query: str) -> str:
    ...
```

**Decorator flow**

1. Start a `tool` span (name, args, parent agent context).
2. Ask Debrix: any active mock for this tool?
3. If yes → apply rule (delay / error / fixed return); finish span with `debrix.mocked=true`.
4. If no → call the real function; record input/output as usual.

Any stack that ends up invoking these functions when the model calls a tool (Anthropic/OpenAI tool use, LangChain tools, custom runners, etc.) is mockable **as long as** execution goes through the decorated function (or a Debrix tool runner that applies the same check).

**Not mockable without a hook:** a bare `def foo()` wired to the LLM with no `@trace_tool` / Debrix runner.

------------------------------------------------------------------------

# 5. Mocking MCP Tools

Same rule engine; different transport.

```python
from debrix.mcp import MockableClient

client = MockableClient(real_client, debrix_url="http://127.0.0.1:…")
result = await client.call_tool("search", {"q": "..."})
```

**Client flow**

1. On `call_tool(server/tool, args)`, resolve mocks from Debrix.
2. Match → return canned MCP result or surface the configured error/timeout; emit `mcp` (or `tool`) span with `debrix.mocked=true`.
3. No match → forward to the real MCP client / server.

**v1 scope:** document the wrapper pattern in `examples/`; do not require MITM of arbitrary MCP transports.

**Later:** optional local proxy between any MCP client and servers for users who cannot switch clients.

------------------------------------------------------------------------

# 6. Mock Rule Shapes

Stored in the desktop app (SQLite or equivalent); resolved over a small localhost HTTP API the SDK can call.

| Mode | Behavior |
| ---- | -------- |
| **Fixed response** | Return canned string/JSON as the tool result |
| **Error / timeout** | Raise or return tool/MCP error (`timeout`, failure, malformed) |
| **Partial failure** | Success-shaped body that is truncated, wrong, or incomplete |

Optional **`delay_ms`** applies to any mode (sleep before return/raise). There is no separate “delay” mode — legacy `mode=delay` rows migrate to `fixed`.

**Master switch:** app setting `mocks_enabled` (default on). When off, `/mocks/resolve` always passthrough; per-rule `enabled` flags are unchanged.

**Matching (v1)**

- Primary key: tool name (local) or `server + tool` (MCP).
- Optional `match_args` JSON object: **subset equality** (every matcher key must equal the call arg; extra call args ignored). Empty/`{}` = wildcard.
- Resolution: most-specific subset match wins; else wildcard; else passthrough. Multiple rules per tool allowed.
- Toggle per rule: enabled / disabled without deleting.

**UX helpers**

- “Mock from last call” — copy last recorded real output into a fixed response.
- Discover tools from recent spans if not explicitly registered.

------------------------------------------------------------------------

# 7. Desktop UI + Trace Visibility

**Panel (name: Tool Mocks)**

- List local tools and MCP tools Debrix knows about.
- Per-tool: enable toggle, mode, payload / error type, delay.
- Clear indication when Debrix is unreachable (SDK passthrough to real tools).

**Waterfall**

- Badge or attribute on mocked spans: `debrix.mocked=true`.
- Same detail panel as normal tools (args + returned mock body or error).

------------------------------------------------------------------------

# 8. Shared Hook with Deterministic Replay

Phase 4 Replay (Mode A) reuses the same interception points — see [Replay Design](./Replay_Design.md).

| Mode | What the hook returns |
| ---- | --------------------- |
| Live | Real local fn / MCP |
| Mock | UI-defined rule |
| Replay | Recorded output from a historical trace (tool sequence) |

When a replay session is active, replay beats mock rules for matching tools. Response may be `{ "action": "replay", result?, error? }` in addition to mock / passthrough.

------------------------------------------------------------------------

# 9. App ↔ SDK Contract

Resolve shares the OTLP HTTP port (`:17418` by default):

```text
SDK  →  POST  http://127.0.0.1:17418/mocks/resolve
        body: { kind: "tool"|"mcp", name, server?, arguments }
        ←  { "action": "passthrough" }
           | { "action": "mock", rule_id?, delay_ms?, result?, error?: { kind, message } }
           | { "action": "replay", result?, error?: { kind, message } }
```

- If Debrix is down or times out resolving (~200ms): **passthrough** (never block the agent on the debugger).
- Emit OTLP spans regardless of mock vs live (OTLP to `:17418` unchanged).
- CRUD for rules is via Tauri commands (`list_mock_rules`, `upsert_mock_rule`, …), not this HTTP surface.

------------------------------------------------------------------------

# 10. Phase 3 Build Order (aligned with roadmap)

**Shipped:**

1. Rule store + `POST /mocks/resolve` in the Tauri app (OTLP port).
2. `@trace_tool` mock check (local tools).
3. `MockableClient` for MCP in SDK + `examples/mcp-mock-demo`.
4. Tool Mocks UI + waterfall `mocked` badge.
5. Demo: `examples/basic-agent/mock_chaos_run.py` (arg-specific timeout → fallback).

**Exit criteria**

- Toggle mock → next agent run hits mock → span marked mocked.
- Portfolio story: “chaos testing for agent tools, locally” (local + MCP).

------------------------------------------------------------------------

# 11. Risks & Mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Users expect transparent MCP mocking without code changes | Document v1 wrapper requirement; proxy is Phase 3.1+ |
| Local tools bypass decorator | Teach `@trace_tool` / shared tool runner in examples |
| Mock resolve adds latency or flakes | Short timeout + passthrough on failure |
| Naming confusion (IDE MCP vs Tool Mocker) | UI copy: “Tool Mocks”; docs keep the table in §1 |

------------------------------------------------------------------------

# Related Documents

| Document | Role |
| -------- | ---- |
| [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) | §2.2 feature definition |
| [Product Roadmap](./Product_Roadmap.md) | Phase 3 sequencing |
| [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) | Decorator / span model mocks plug into |
| [Product Vision Evolution](./Product_Vision_Evolution.md) | DevTools loop (Observe → Mock → Replay → Eval) |
