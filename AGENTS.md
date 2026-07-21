# AGENTS.md — Debrix (private app)

Guidance for AI coding agents working in this multi-repo workspace. Append new
product/engineering decisions under **Decision log** so they stick across chats.

## Repo map

| Repo | Visibility | Role |
| ---- | ---------- | ---- |
| `debrix-app` (this repo) | **Private** | Desktop app, landing site, OTLP/MCP servers, UI, demos under `examples/` |
| `debrix-sdk` | Public | Python instrumentation (`pip install debrix`) |
| `debrix-plugin` | Public | IDE plugins + third-party agent skills (`skills/`) |

Treat anything in `debrix-app` that is not already published via the SDK or
plugin as **internal** until explicitly opened.

## Product knowledge (Notion — authoritative)

**Source of truth for product, brand, engineering specs, and sales docs is Notion —
not a local `docs/` folder.**

Root: [Debrix Notion](https://app.notion.com/p/Debrix-3a33f7be0f4d808bad14f306c464bf5f)

### Canonical thesis

**Working Docs → Research → Product Thesis — Interactive Debugger** is the
north-star product document. Knowledge Base pages are *derived* from it
(Vision, Positioning, Principles, Features, Roadmap, Sales, Brand). If a KB
page conflicts with the thesis, update the KB page — or revise the thesis
deliberately. Do not dump old local markdown into Notion; synthesize into the
right page.

When you need product/design context, **fetch the matching Notion page via the
Notion MCP** before inventing or copying from memory. For strategy questions,
start with the Product Thesis, then the specific KB page.

### Structure

```text
Debrix
├── Knowledge Base (Authoritative)
│   ├── Product
│   │   ├── Vision
│   │   ├── Positioning
│   │   ├── Principles
│   │   ├── Features
│   │   │   ├── Tool Mocker
│   │   │   └── Deterministic Replay
│   │   ├── SDK
│   │   ├── Architecture
│   │   │   └── Semantic Model
│   │   ├── Roadmap
│   │   └── FAQs
│   │
│   ├── Brand
│   │   ├── Messaging
│   │   ├── Voice & Tone
│   │   ├── Website Copy
│   │   ├── Design System
│   │   └── Social Strategy
│   │
│   ├── Engineering
│   │   ├── ADRs
│   │   ├── Standards
│   │   └── APIs
│   │       ├── OTLP Contract
│   │       └── IDE MCP Setup
│   │
│   └── Sales
│       ├── ICP
│       ├── Competitors
│       ├── Objections
│       └── Pricing
│
└── Working Docs
    ├── RFCs
    ├── PRDs
    ├── Research
    │   └── Product Thesis — Interactive Debugger
    ├── Experiments
    ├── Meeting Notes
    └── Launch Plans
```

### Where to look (quick map)

| Need | Notion path |
| ---- | ----------- |
| Canonical thesis / strategy | Working Docs → Research → Product Thesis |
| One-liner / GTM / anti-messages | Knowledge Base → Product → Positioning (also Brand → Messaging) |
| Full product idea & workflow | Knowledge Base → Product → Features |
| Strategy / moats | Knowledge Base → Product → Vision |
| Build order / FW versions / Gate | Knowledge Base → Product → Roadmap |
| MVP system shape | Knowledge Base → Product → Architecture |
| Span kinds / `debrix.*` attrs | Knowledge Base → Product → Architecture → Semantic Model |
| SDK layering | Knowledge Base → Product → SDK |
| OTLP wire contract | Knowledge Base → Engineering → APIs → OTLP Contract |
| IDE MCP install | Knowledge Base → Engineering → APIs → IDE MCP Setup |
| Tool mock rules | Knowledge Base → Product → Features → Tool Mocker |
| Replay (tools / LLM stubs) | Knowledge Base → Product → Features → Deterministic Replay |
| Brand / landing copy | Knowledge Base → Brand → * |
| ICP / competitors / pricing | Knowledge Base → Sales → * |

### Updating product docs

1. Edit the Notion page (Knowledge Base for durable truth; Working Docs for drafts).
2. Do **not** recreate a local `docs/` tree for product specs.
3. When a Working Doc is finalized, promote it into the Knowledge Base.
4. Never mirror private Notion content into public `debrix-plugin` skills.

## Public surface rules (critical)

When editing **`debrix-plugin`** (especially `skills/**`) or other public
artifacts, third-party agents only need:

- How to install/configure the public SDK
- How to call public MCP tools and interpret their outputs
- User-facing product names (Traces, Tool Mocks, Deterministic Replay, Mark failed)
- Default ports (`OTLP :17418`, `MCP :17419`) and public env vars

### Do not leak into public repos / skills

- Private paths: `examples/basic-agent/…`, `apps/desktop/…`, Notion Knowledge Base URLs/content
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
   never copy-paste from Notion or app source comments.
4. If unsure whether something is public: omit it and point to the SDK README
   or Debrix UI copy.

## Working in this private repo

- Prefer existing patterns in `apps/desktop` (Tauri + React).
- Landing / marketing site lives in `apps/landing` (Astro + Vue).
- This repo is a **pnpm workspace** — install from the root (`pnpm install`).
  Root scripts: `dev:desktop`, `dev:landing`, `build:desktop`, `build:landing`.
- Product/design docs live in **Notion** (see above) — do not mirror them
  wholesale into public plugin skills.
- Demo agents under `examples/` are for local/dev; they are not a public API.

## Decision log

### 2026-07-22 — Full local capture is the only capture mode

**Context:** Preview/Off settings did not apply to replay attributes, so the
capture policy was misleading while exact replay, branching, comparisons, and
verification require complete inputs and outputs.

**Decision:** Debrix always stores complete instrumented message/response
payloads locally, with bounded previews retained only for fast rendering.
Remove the desktop capture selector, `DEBRIX_CAPTURE_MESSAGES`, persisted
`captureMessages`, and the `set_capture_policy` Tauri/MCP surfaces. Payload
size and preview-length limits remain. LLM Details show request/response
sections and suppress duplicate replay input/output metadata; Raw retains the
complete machine record.

### 2026-07-22 — Agent boundaries capture structured arguments

**Context:** Nested agent investigations need the inputs to each coordinator
and sub-agent boundary, not only tool replay inputs.

**Decision:** `@trace_agent` records JSON-safe bound function arguments,
including defaults, on the public `debrix.agent.arguments` span attribute.
Agent return values remain uncaptured. Context-managed agents may attach the
same field explicitly with `trace_agent("name", arguments={...})`. Keep this
attribute distinct from `debrix.replay.input`, which remains tool/MCP/LLM
replay data.

### 2026-07-21 — Shared forensic design system and Failure-first shell

**Context:** The desktop's icon-only Observe / IDE / Mocks / Memory navigation,
dark-first raw colors, and landing-only typography could not support the
Failure Workspace or equal-quality light and dark schemes without drift.

**Decision:** `packages/design-system` is the framework-neutral source for
Debrix fonts and primitive → semantic → component tokens. Desktop and landing
consume it while retaining framework-local components. Theme family
(`data-theme="debrix"`) is separate from resolved light/dark scheme; the stored
preference is System / Light / Dark, defaults to System, migrates
`debrix.theme`, and is applied before React mounts. Teal means verified, neutral
means recorded, amber means edited/diagnostic, blue means live, and red means
failed; text labels remain mandatory.

The desktop shell uses hash routes and a collapsible labelled sidebar for
Traces, Tool Mocks, Connections, Appearance, and Data & Capture. At narrow
desktop widths the sidebar collapses and evidence opens in a drawer. Keep
Failures absent from navigation until FW-v1 promotion, persistence, navigation,
and investigation history are functional; then make Failures the default and
use “Promote to Failure” as the Traces bridge. The landing layout and messaging
remain unchanged, but its investigation demo uses the same provenance and
status tokens. The authoritative detail lives in Notion → Brand → Design
System.

### 2026-07-21 — Gate-ready landing tells the complete Failure → Fix story

**Context:** The public landing previously described only the shipped foundation
(Observe, IDE MCP, Tool Mocker, Replay) and implied that the product itself was
unfinished. The intended public launch point is after FW v1–v3 and Gate, before
the desktop is handed to a small group of engineers.

**Decision:** The landing presents Debrix as a complete interactive debugger:
Failure → Reproduce → Modify → Prevent. The hero proves the deeper controlled-
forensics model with an immutable failure, multiple diagnostic branches,
recorded/edited/live provenance, a bounded finding, and a real fix verified with
no exploratory overrides. Observability platforms remain complementary; the
landing does not advertise unshipped imports or automatic root-cause analysis.
Desktop distribution remains controlled through the waitlist with no public
download or pricing table. Selected engineers receive their first three months
of Pro free. Keep code copy and the relevant Notion Brand/Product pages
synchronized.

### 2026-07-20 — Product docs live in Notion (no local `docs/`)

**Context:** Private specs lived in `debrix-app/docs/`; agents and humans needed
a single durable place with the Knowledge Base / Working Docs split.

**Decision:** Notion Debrix workspace is authoritative. The **Product Thesis**
(Working Docs → Research) is canonical; Knowledge Base pages are synthesized
from it (not pasted local markdown). Brand pages mirror `apps/landing`. Local
`docs/` is retired. `AGENTS.md` carries the structure map and instructs agents
to fetch Notion via MCP. Public surface rules still forbid leaking private
Notion content into `debrix-plugin`.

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
`get_status`, `get_settings`, `mark_trace_failed`,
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
Documented in Notion Knowledge Base → Product → Roadmap (Phase 9 / M9). Build
only after the local loop (incl. interactive replay) is solid — not as a
monitoring product.

### 2026-07-19 — Locked positioning: interactive debugger for AI agents

**Context:** Research vs Laminar/observability stack; need shared GTM language.

**Decision:** Public and internal identity is **“Debrix is the interactive
debugger for AI agents.”** North-star phrase: **“From production failure to
verified fix in minutes.”** Do not lead with “AI observability platform.”
Shareable docs: Notion → Product → Positioning and Features. Roadmap adds
Phase 7 Interactive/span-level replay as the research-backed differentiator
after Failure-to-Eval + early access.

### 2026-07-20 — Early access Gate before desktop binary

**Context:** Phase 6 early access was about to hand out unsigned macOS builds
without auth, product telemetry, or a way to disable redistributed/old apps.

**Decision:** Do not distribute the desktop binary until Phase 6 **Gate** ships
(Notion Knowledge Base → Product → Roadmap):

- **Updater:** skip until Apple Developer + notarization; manual `.dmg` links
- **Observability:** PostHog product analytics + Sentry (or equivalent) crash/
  error reporting — distinct from agent OTLP on `:17418`; no prompt/tool
  payloads in analytics
- **Remote config / kill:** startup + periodic check against control API;
  `min_app_version`, feature disables, ~72h offline grace
- **Auth:** invite allowlist + passwordless login; store IP, coarse geo,
  install UUID (not MAC), app/OS version on login
- **Device caps:** global default `max_devices = 10`, per-account override;
  admin revoke of account or single device from day one

Phase 8 monetization reuses Gate identity/remote-config/analytics; it does not
re-introduce them from scratch.

**Follow-up:** Implement control API + Tauri login/config check + PostHog/
Sentry before first invitee download.
