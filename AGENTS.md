# AGENTS.md — Debrix (private app)

Guidance for AI coding agents working in this multi-repo workspace. Append new
product/engineering decisions under **Decision log** so they stick across chats.

## Repo map

| Repo | Visibility | Role |
| ---- | ---------- | ---- |
| `debrix-app` (this repo) | **Private** | Desktop app, landing site, OTLP/MCP servers, UI, docs, demos under `examples/` |
| `debrix-sdk` | Public | Python instrumentation (`pip install debrix`) |
| `debrix-plugin` | Public | IDE plugins + third-party agent skills (`skills/`) |

Treat anything in `debrix-app` that is not already published via the SDK or
plugin as **internal** until explicitly opened.

## Public surface rules (critical)

When editing **`debrix-plugin`** (especially `skills/**`) or other public
artifacts, third-party agents only need:

- How to install/configure the public SDK
- How to call public MCP tools and interpret their outputs
- User-facing product names (Observe, Tool Mocker, Deterministic Replay, Mark failed)
- Default ports (`OTLP :17418`, `MCP :17419`) and public env vars

### Do not leak into public repos / skills

- Private paths: `examples/basic-agent/…`, `apps/desktop/…`, `docs/*.md`
- Storage: SQLite / DuckDB / blob dirs / `settings.json` paths / Application Support layouts
- Wire protocol internals beyond what the **public SDK README** already documents
  (prefer “call `force_flush()`” over gzip/`blob_ref`/`POST /v1/payloads` detail)
- Product design jargon from private docs (Replay Mode A/B, Pro flags like
  `advanced_replay_enabled`, roadmap tiers unless already public)
- UI implementation details (which dialog pins what, panel file names)
- Internal attribute schemas that agents never query via MCP
- Roadmap / pricing / licensing plans that are not shipped to users yet

### Safe cross-repo sync pattern

1. Change behavior in `debrix-app` and/or `debrix-sdk` first.
2. Update public SDK README if the user-facing API changed.
3. Update `debrix-plugin/skills` to match **only** that public surface —
   never copy-paste from `docs/` or app source comments.
4. If unsure whether something is public: omit it and point to the SDK README
   or Debrix UI copy.

## Working in this private repo

- Prefer existing patterns in `apps/desktop` (Tauri + React).
- Landing / marketing site lives in `apps/landing` (Astro + Vue).
- This repo is a **pnpm workspace** — install from the root (`pnpm install`).
  Root scripts: `dev:desktop`, `dev:landing`, `build:desktop`, `build:landing`.
- Product/design docs live under `docs/` — do not mirror them wholesale into
  public plugin skills.
- Demo agents under `examples/` are for local/dev; they are not a public API.

## Decision log

### 2026-07-19 — pnpm workspace (no Turbo yet)

**Context:** Added `apps/landing` beside `apps/desktop`; nested installs drifted
(pnpm 9 vs 10).

**Decision:** Root `pnpm-workspace.yaml` covers `apps/*` and `packages/*`.
Single lockfile at repo root; `packageManager` is `pnpm@10.12.4`. Defer
Turborepo until shared packages or CI caching justify it.

### 2026-07-19 — Public plugin skills must not leak app internals

**Context:** `debrix-plugin` is public. Skills (`debrix-debug`,
`debrix-instrument`) are loaded by third-party IDE agents.

**Decision:** Skills describe only the public SDK + MCP workflow. Strip private
example paths, storage layout, wire-protocol minutiae, and Mode A/B design
language. Codex plugin copy must not name the local SQLite store.

**Follow-up:** Keep appending decisions here when we open or close public surface
area (new MCP tools, SDK APIs, pricing messaging, etc.).

### 2026-07-19 — Shared services for Tauri + MCP; write MCP tools public

**Context:** IDE agents needed mocks / capture / mark-failed / replay, not just
Observe reads. Duplicating Tauri command logic into MCP would drift.

**Decision:** Domain use-cases live in `apps/desktop/src-tauri/src/services/`
(mocks, settings, traces, replay, status, memory). Tauri commands and MCP tools
are thin adapters. New dual-surface capabilities land in `services/` first.

**Public MCP additions** (document in `debrix-plugin` skills only):
`get_status`, `get_settings`, `set_capture_policy`, `mark_trace_failed`,
`list_mocks` / `upsert_mock` / `set_mock_enabled` / `delete_mock` /
`set_mocks_enabled` / `discover_tools`, `preview_replay` / `start_replay` /
`cancel_replay` / `get_replay_status`, `memory_summary`. Replay modes in public
copy: “tools only” / “tools + LLM stubs” — not Mode A/B.

**Deferred:** gated memory delete via MCP; `create_eval_from_trace` (Phase 5).

### 2026-07-19 — Prod surface is failed-trace import, not monitoring

**Context:** Tempting to capture production logs in Debrix; mock/replay would stay
local-only.

**Decision:** Do **not** build production log monitoring. North-star enabler is
one-way **import / sync of failed production traces** into the local debug
loop (Observe → IDE → Mock → Replay → Eval). Mock and replay remain local-only.
Documented in `docs/Product_Roadmap.md` Phase 9 / milestone M9. Build only after
the local loop (incl. interactive replay) is solid — not as a monitoring product.

### 2026-07-19 — Locked positioning: interactive debugger for AI agents

**Context:** Research vs Laminar/observability stack; need shared GTM language.

**Decision:** Public and internal identity is **“Debrix is the interactive
debugger for AI agents.”** North-star phrase: **“From production failure to
verified fix in minutes.”** Do not lead with “AI observability platform.”
Shareable docs: `docs/Positioning_and_Messaging.md`, `docs/Product_Overview.md`.
Roadmap adds Phase 7 Interactive/span-level replay as the research-backed
differentiator after Failure-to-Eval + early access.
