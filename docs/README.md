# Debrix docs

Private product specs and plans. Safe to share this folder with GTM, social, advisors, or new teammates.

## Start here by role

| If you are… | Read first |
| ----------- | ---------- |
| Social / content / marketing | [Positioning & Messaging](./Positioning_and_Messaging.md) |
| Want the full idea & direction | [Product Overview](./Product_Overview.md) |
| Planning what to build next | [Product Roadmap](./Product_Roadmap.md) |
| Engineering implementation | Roadmap → then the design docs below |

**Locked one-liner:** Debrix is the **interactive debugger for AI agents.**

---

## Doc index

### Strategy & GTM

| Doc | Purpose |
| --- | ------- |
| [Positioning & Messaging](./Positioning_and_Messaging.md) | Category claim, analogies, feature talk-tracks, anti-messages |
| [Product Overview](./Product_Overview.md) | Complete idea, workflow, now vs next, where we’re moving |
| [Product Vision Evolution](./Product_Vision_Evolution.md) | Strategy depth: moats, commercialization layers |
| [Product Roadmap](./Product_Roadmap.md) | Phased build order, milestones, exit criteria |

### Product / engineering specs

| Doc | Purpose |
| --- | ------- |
| [Architecture & Product Spec (V2)](./Architecture_Agent_Observability_v2.md) | MVP features and system shape |
| [Semantic Model](./Semantic_Model.md) | Shared span-kind and attribute-key contract |
| [OTLP Contract](./OTLP_Contract.md) | Local OTLP/HTTP on `:17418` wire contract |
| [Python SDK Integration Strategy](./Python_SDK_Integration_Strategy.md) | Instrumentation layers |
| [Tool Mocker Design](./Tool_Mocker_Design.md) | Local + MCP tool interception and mock rules |
| [Replay Design](./Replay_Design.md) | Session replay (tools + selective LLM stubs) |
| [IDE MCP Setup](./IDE_MCP_Setup.md) | Cursor · Claude · Codex plugins + MCP |

---

## Snapshot (as of 2026-07)

| Status | Capability |
| ------ | ---------- |
| ✅ Shipped | Observe, IDE MCP, Tool Mocker, Replay (tools + LLM stubs) |
| ⬜ Next | Failure-to-Eval → Early access → Interactive/span-level replay → Pro → Failed-trace import |

Do **not** copy private paths, storage layouts, or unreleased pricing into public plugin skills or social posts — see [Positioning & Messaging](./Positioning_and_Messaging.md) and repo `AGENTS.md`.
