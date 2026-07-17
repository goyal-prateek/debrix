# Python SDK Integration Strategy

> **Doc map**
>
> - [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) — system architecture this SDK plugs into (OTel → local app → IDE MCP)
> - [Product Vision Evolution](./Product_Vision_Evolution.md) — why open standards and agent-runtime semantics matter for DevTools positioning
> - [Product Roadmap](./Product_Roadmap.md) — when core SDK ships vs adapters / OpenInference / wrappers
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — `@trace_tool` + MCP client hooks for mocking
> - **This doc** — instrumentation approaches and recommended SDK layering

## Goal

Design an SDK that captures rich agent execution data (system prompts,
messages, tool calls, thinking blocks, MCP interactions, replay
metadata, etc.) while remaining framework-agnostic and easy to adopt.

This strategy fleshes out the **Integration Layer** described in
[Architecture & Product Spec V2](./Architecture_Agent_Observability_v2.md)
(§3.1: OpenTelemetry + decorator-based instrumentation).

---



# Approach 1: Replace Provider SDK (Wrapper SDK)

Example:

```python
from observability import Anthropic

client = Anthropic()
response = client.messages.create(...)
```



### Pros

- Excellent developer experience.
- Automatically captures prompts, responses, token usage, thinking
blocks, tool calls, streaming events and latency.
- Minimal user code.
- Enables deep provider-specific features.



### Cons

- Must continuously keep up with provider SDK changes.
- Difficult to support many providers and frameworks.
- Developers may hesitate to replace official SDKs.
- High long-term maintenance burden.

---



# Approach 2: Manual Recording API

Example:

```python
record_llm_request(...)
record_llm_response(...)
```



### Pros

- Framework agnostic.
- Simple implementation.
- Stable API with very low maintenance.



### Cons

- Developers must remember to instrument every call.
- Easy to miss instrumentation.
- Doesn't work well when LLM calls are hidden inside frameworks.

---



# Approach 3: Decorator & Semantic Span SDK

Example:

```python
@trace_tool
def search():
    ...

@trace_agent
def planner():
    ...

with trace_span("Reflection"):
    ...
```



### Pros

- Captures logical application structure instead of only provider
calls.
- Naturally supports nested agents and sub-agents.
- Independent of LLM provider.
- Fits OpenTelemetry context propagation.
- Low maintenance.



### Cons

- Does not automatically capture prompts/responses.
- Requires developers to instrument important logical boundaries.

---



# Approach 4: Existing OpenTelemetry / OpenInference Instrumentation

Example:

```python
from openinference.instrumentation.anthropic import AnthropicInstrumentor

AnthropicInstrumentor().instrument()
```



### Pros

- Reuses community-maintained instrumentation.
- Automatically captures provider-specific payloads.
- Compatible with existing OpenTelemetry ecosystem.
- No need to maintain wrappers for every SDK.
- Future improvements come from the ecosystem.



### Cons

- Coverage varies by provider/framework.
- Less control over captured metadata.
- May require custom enrichment for replay and evaluation features.

---



# Comparison

---

  Approach                      DX          Maintenance   Framework        Automatic Prompt      Recommended
                                                          Agnostic         Capture               

---

  Wrapper SDK                   Excellent   High          Medium           Yes                   Optional

  Manual API                    Poor        Very Low      Excellent        Only if user records  Fallback

  Decorators & Semantic Spans   Good        Low           Excellent        No                    Core SDK

  OpenTelemetry/OpenInference   Excellent   Low           Good             Yes (where supported) Primary
                                                                                             integration

---

---



# Final Recommendation

The SDK should **not** revolve around replacing provider SDKs.

Instead, structure it into two layers:

## 1. Instrumentation Layer (Core)

Provide stable primitives:

- `trace_agent`
- `trace_tool`
- `trace_span`
- automatic context propagation
- replay metadata
- evaluation metadata

This captures the logical execution tree of an agent system and
naturally supports nested agents, sub-agents, MCP calls, and custom
workflows.

## 2. Integration Layer

Support multiple ways to populate LLM-specific data:

1. **Primary:** Existing OpenTelemetry/OpenInference instrumentors.
2. **Framework adapters:** Thin integrations for popular agent
  frameworks.
3. **Optional wrapper SDKs:** For developers who prefer maximum
  automation.
4. **Manual recording API:** As a fallback for unsupported runtimes.

---



# Design Principle

Treat the **agent runtime** as the primary unit of observability---not
the individual LLM call.

Everything should map into a small, provider-agnostic semantic model:

- Agent
- LLM Call
- Tool Call
- MCP Call
- Memory
- Evaluation
- Human Interaction
- Custom Span

This keeps the platform extensible while allowing new providers and
frameworks to plug into the same visualization, replay, and evaluation
pipeline (see MVP features in
[Architecture & Product Spec V2](./Architecture_Agent_Observability_v2.md)
and the debugging-loop moats in
[Product Vision Evolution](./Product_Vision_Evolution.md)).

---



# Related Documents


| Document                                                                     | Role                                                                                      |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) | Where SDK traces land: local OTel receiver (:17418), SQLite, MCP exposure to IDEs          |
| [Product Vision Evolution](./Product_Vision_Evolution.md)                    | Strategic rationale for open standards, semantic agent metadata, and IDE/MCP integrations |
| [Product Roadmap](./Product_Roadmap.md)                                       | Build order: Phase 1 ships decorators + `record_messages`; adapters/wrappers deferred     |
| [Tool Mocker Design](./Tool_Mocker_Design.md)                               | How `@trace_tool` and MCP wrappers become mock/replay interception points                 |


