# Agentic Observability & Evaluation Platform

**Architecture & Product Specification Document (V2)**

**Target Objective:** Portfolio project designed to demonstrate enterprise-grade AI infrastructure engineering, distributed systems architecture, and developer-centric product design (DevEx).

> **Doc map**
>
> - **This doc** — MVP architecture, features, and tech stack for the local desktop platform
> - [Positioning & Messaging](./Positioning_and_Messaging.md) / [Product Overview](./Product_Overview.md) — locked debugger positioning
> - [Product Vision Evolution](./Product_Vision_Evolution.md) — strategic shift from “AI Observability” to “AI Agent DevTools”
> - [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) — how the developer SDK captures agent execution data
> - [Product Roadmap](./Product_Roadmap.md) — phased build order (Observe → IDE MCP → Mocker → Replay → Eval → Interactive Replay → Pro → Import)
> - [Tool Mocker Design](./Tool_Mocker_Design.md) — local + MCP tool interception and mock rules

------------------------------------------------------------------------

# 1. Executive Summary & Product Vision

The current AI engineering ecosystem is saturated with tools for production monitoring. However, there is a critical gap in the **inner dev loop**—the active local development phase where engineers are building multi-agent systems and Model Context Protocol (MCP) interactions.

This product is a **Native macOS Desktop Application** acting as a local OpenTelemetry collector, active development sandbox, and an MCP context provider for IDEs. It allows developers to:

- trace LLM reasoning
- intercept local MCP tool calls
- mock external server responses
- use AI coding assistants to auto-patch failing prompts

> **Related:** The broader positioning and commercialization path that builds on this MVP is covered in [Product Vision Evolution](./Product_Vision_Evolution.md).

------------------------------------------------------------------------

# 2. Core Features (MVP)

## 2.1 The Trace Waterfall (End-to-End Lineage)

A deeply nested UI visualizing the complete hierarchy of an agent's reasoning loop. Developers can drill down from the main User Request span into sub-spans to pinpoint latency bottlenecks or logic loops.

## 2.2 The Tool Mocker (Active Interception)

A developer can mock **local tools** (codebase functions registered with the LLM) and **MCP tool** responses (e.g., simulating a database timeout) directly from the desktop UI—without running the real implementation or hitting live endpoints.

v1 intercepts at Debrix SDK hooks (`@trace_tool` for local tools; a Debrix-aware MCP client wrapper for MCP). Full transparent MCP proxy is deferred.

> **Related:** Interception model, rule shapes, IDE-MCP vs Tool-Mocker distinction, and shared hook with Replay — [Tool Mocker Design](./Tool_Mocker_Design.md).

## 2.3 One-Click "Failure-to-Eval" Pipeline

When an agent fails locally, a single click extracts the system prompt, user payload, and available tools, saving them to a local workspace file (`agent_evals.json`) for regression testing.

## 2.4 Deterministic Replay Sandbox

The ability to pull a historical trace, hit a "Replay" button, and feed the exact sequence of historical tool inputs back into the local agent instance to reproduce non-deterministic bugs reliably.

## 2.5 AI-Assisted Auto-Patching (IDE MCP Integration)

The macOS app exposes its own local MCP server interface. Developers can connect local AI coding assistants (like Cursor, Claude Code, or GitHub Copilot) directly to the observability tool.

When an agent loop fails, the developer can ask their IDE to:

> read the latest failed trace, identify the prompt hallucination, and suggest a fix to the Python code.

This creates a closed-loop AI debugging environment directly inside the editor.

> **Related:** These MVP features map to the full debugging loop (Observe → Replay → Eval → RCA → Patch → Review → Regression) in [Product Vision Evolution](./Product_Vision_Evolution.md).

------------------------------------------------------------------------

# 3. Architectural Decisions & Trade-offs

## 3.1 The Integration Layer: OpenTelemetry over a Network Proxy

A lightweight Python wrapper around the standard OpenTelemetry (OTel) SDK allows deep code-level instrumentation (using decorators) to capture both network payloads and precise local execution latencies.

> **Related:** Approach trade-offs (wrapper SDK vs decorators vs OpenInference) are detailed in [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md).

## 3.2 The Client Layer: A macOS App

A native macOS application featuring Dribbble-quality neumorphic design acts directly as a local OTel receiver listening on **port 17418**. This provides zero-latency rendering and eliminates the complex "Docker Tax" required by web-based observability tools.

------------------------------------------------------------------------

# 4. High-Level Architecture Diagram

```text
[ Developer's Python Application ]
├── Anthropic SDK / LangChain
└── @trace_tool wrapped local functions
│
│ (Sends OTel Traces locally via HTTP)
▼
[ Local macOS Application (The Product) ]
├── Embedded OTel Receiver (:17418)
├── Local SQLite (Fast trace storage)
└── Active Interceptor Core (Mocks responses)
│
│ (Exposes traces via MCP Server protocol)
▼
[ Developer's IDE (Cursor / Claude Code) ]
    └── Agent reads trace, auto-patches local code
```

------------------------------------------------------------------------

# 5. Tech Stack Recommendations

| Component       | Technology Choice     | Rationale                                                                 |
| --------------- | --------------------- | ------------------------------------------------------------------------- |
| Desktop Client  | Tauri (Rust) or Electron | Native-feeling macOS app using React for complex waterfall visualizations |
| UI Framework    | React + Tailwind      | Fastest path to executing complex neumorphic interfaces                   |
| Client Storage  | SQLite (Local)        | Zero-setup local database embedded in the desktop app                     |
| Developer SDK   | Python (OTel)         | Python wrapper around `opentelemetry-sdk` ensures standardization         |

> **Related:** SDK layering (instrumentation primitives + OpenInference integrations) is specified in [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md).

------------------------------------------------------------------------

# Related Documents

| Document | Role |
| -------- | ---- |
| [Product Vision Evolution](./Product_Vision_Evolution.md) | Evolves this architecture’s vision toward AI Agent DevTools / Debugger positioning, moats, and commercialization phases |
| [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) | Deepens §3.1 Integration Layer—recommended two-layer SDK (decorators + OTel/OpenInference) |
| [Product Roadmap](./Product_Roadmap.md) | Sequences Architecture MVP features into build phases with exit criteria |
| [Tool Mocker Design](./Tool_Mocker_Design.md) | How §2.2 interception works for local tools and MCP |

**Source:** Converted from `Architecture_Agent_Observability_v2.pdf`
