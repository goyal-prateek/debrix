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

### Decision precedence and freshness

Notion is the durable source of truth, but implementation context is
freshness-aware. Before planning or implementing a scoped phase, read these
together in this order:

1. The latest explicit user decisions and approved plan in the active chat.
2. The active Working Doc, delivery tracker, RFC, and sub-phase plan linked to
   the work.
3. The Product Thesis and derived Knowledge Base pages as the strategic
   baseline and broader constraint set.

A newer deliberate decision in the chat or active plan takes precedence for
its stated scope. Do not silently replace it with older canonical wording.
Capture the decision in the relevant Working Doc/RFC, then reconcile the
Knowledge Base so Notion becomes current durable truth. Newer scoped decisions
do not implicitly override unrelated product constraints.

When you need product/design context, **fetch the matching Notion page via the
Notion MCP** and read the active chat/approved plan plus linked planning pages
before inventing or copying from memory. For strategy questions, use the
Product Thesis and specific KB page as the baseline, then apply newer deliberate
decisions from the active planning chain.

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
│   │   │   ├── Semantic Model
│   │   │   └── Failure Workspace Domain Model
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
    ├── Launch Plans
    └── Deferred Scope Register
```

### Where to look (quick map)

| Need | Notion path |
| ---- | ----------- |
| Canonical thesis / strategy | Working Docs → Research → Product Thesis |
| Current scoped decisions | Active chat + approved plan + linked Working Docs / RFCs |
| Deferred scope / decisions | Working Docs → Deferred Scope Register |
| One-liner / GTM / anti-messages | Knowledge Base → Product → Positioning (also Brand → Messaging) |
| Full product idea & workflow | Knowledge Base → Product → Features |
| Strategy / moats | Knowledge Base → Product → Vision |
| Build order / FW versions / Gate | Knowledge Base → Product → Roadmap |
| MVP system shape | Knowledge Base → Product → Architecture |
| Failure aggregate / immutable evidence | Knowledge Base → Product → Architecture → Failure Workspace Domain Model |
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

### Deferral protocol

Use the [Deferred Scope Register](https://app.notion.com/p/cfda446d09574370ac248d48a99bf93e)
for deliberate scope exclusions, postponed decisions, and cross-version work
that could otherwise be forgotten. Do not duplicate ordinary work that is
already sequenced in a later sub-phase unless the active plan explicitly
defers or excludes it.

When making a deferral, create or update its register row immediately with:

- What is deferred and where it was deferred from.
- Planned pickup stage and mandatory next review gate.
- Reason, impact, dependencies, and concrete pickup criteria.
- Source and destination links plus any constraints or comments.
- Status and last-reviewed date; append dated review history in the row page.

Before marking **any product version** complete, query every open row (`Deferred`
or `Review now`) and decide one of the following for each item:

1. **Pick up:** set `Picked up`, link the destination plan, and add the work to
   that plan's scope and completion gates.
2. **Carry forward:** keep `Deferred`, update planned pickup, next review gate,
   last-reviewed date, and append the rationale to review history.
3. **Drop:** set `Dropped` and record why it is no longer wanted.

The version-completion milestone must link the register and summarize the
review. Do not mark the version complete until every open item has a documented
disposition for that gate.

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

### 2026-07-26 — FW v1 Failure Workspace is complete

**Context:** FW1.0–FW1.7 established durable Failure identity, immutable
evidence, the investigation notebook, reproduction history, and desktop/MCP
parity. FW1.8 finishes the navigation cutover and automated v1 quality gate
without treating automation as a substitute for full-app acceptance.

**Decision:** With no explicit valid destination, the desktop opens bare
`#/failures`; unknown routes recover there with history replacement. Explicit
trace and Failure hashes and both custom-link forms continue to win. The shell
owns the single main-content landmark and keyboard-visible **Skip to
workspace** control, while Failure routes continue to stop trace polling.
Agent/conversation cleanup must disclose that promoted snapshots and pinned
evidence remain preserved. Delete Everything must disclose that Failures,
notebooks, activity, reproduction history, traces, and payloads are removed
while connection and mock settings remain.

FW1.8 adds no individual Failure hard-delete UI and introduces no later-phase
concepts. Repository-wide formatting, all-target, strict-Clippy, library,
desktop, SDK, plugin, and diff checks passed before manual acceptance. The user
completed the full-app checklist on 26 July 2026; FW1.8 is Done, FW v1 is 9/9,
and Checkpoint D is complete. The next product-planning task is **Plan FW v2 —
Controlled Branches**.

### 2026-07-26 — Failure MCP parity uses the shared durable aggregate

**Context:** IDE agents could inspect mutable traces and manage standalone
replay, but they could not reopen a durable Failure, inspect its frozen
evidence, maintain investigation context, or manage a Failure-owned
reproduction after restart.

**Decision:** FW1.7 exposes the shipped Failure Workspace through the same
shared services used by the desktop. Public MCP arguments and response fields
are snake_case; activity `before`/`after` values retain canonical camelCase.
Failure errors remain structured and sanitized. MCP mutations always attribute
the trusted `{ kind: "ide_agent", label: "IDE agent" }` actor, fail-closed
promotion never marks a trace implicitly, and optimistic concurrency remains
mandatory.

The public boundary provides list/detail, layered frozen span and pinned-payload
reads, return-and-focus links, Failure and artifact create/edit operations, and
the full snapshot-backed reproduction lifecycle. Artifact deletion and Failure
hard deletion remain desktop-only. Standalone replay cannot cancel a
Failure-owned session. Public plugin copy must use bounded language such as
“hypothesis” and “reproduction completed,” and must not imply root cause,
verification, regression safety, or outcome satisfaction. Traces remains the
startup route until the FW1.8 cutover.

### 2026-07-22 — Deferred scope has a shared register and completion gate

**Context:** Deferred work was spread across roadmap sections, scope fences,
RFC assumptions, and chat decisions. Items could be intentionally excluded from
one version and then disappear from later planning.

**Decision:** Working Docs → Deferred Scope Register is the durable ledger for
deliberate deferrals. Record each deferral when it is made, including pickup
stage, review gate, rationale, dependencies, criteria, links, and comments.
Before completing any product version, review every open item and either pick
it up, carry it forward with a new gate and dated rationale, or drop it with a
reason. The version cannot be marked complete until that review is documented
in its milestone.

### 2026-07-22 — Failures freeze normalized snapshots and pin payload blobs

**Context:** OTLP ingestion upserts mutable trace/span rows, while normal trace,
agent, and conversation cleanup can remove or truncate trace-owned payloads. A
durable Failure cannot rely on those mutable rows without silently changing or
losing its original evidence.

**Decision:** Promoting a failed trace creates one idempotent Failure with a
normalized, immutable evidence snapshot and a canonical SHA-256 digest. The
snapshot copies trace, span, attribute, and event rows, while Failure-owned pins
retain the existing content-addressed payload blobs. Trace cleanup and payload
truncation preserve pinned evidence through copy-on-write; individual Failure
deletion removes its snapshot and pins without deleting the source trace, and a
blob is reclaimed only when neither a trace nor another Failure references it.
The full SQL, lifecycle, service, error, and future outcome-contract rules live
in Notion → Product → Architecture → Failure Workspace Domain Model and its
accepted FW1.0 RFC. FW v1 exposes outcome-contract state only as “Not defined”;
authoring, validators, Verified/Fixed, and regressions remain FW v3.

### 2026-07-22 — Desktop Failure promotion is confirmed and atomic

**Context:** Traces remain mutable working telemetry, while promoting one
creates a durable Failure and freezes evidence. OTel-OK traces also need an
explicit failure signal before the Failure contract accepts them.

**Decision:** A selected trace with no source-linked Failure always offers
**Promote to Failure** behind a warning dialog. Confirming passes
`markFailedIfNeeded: true`; for an unmarked OTel-OK trace, the desktop marks
`manual_failed` and creates the Failure in the same `BEGIN IMMEDIATE`
transaction, so validation or evidence failure rolls both changes back.
Existing source-linked Failures open immediately without a warning or writes.
FW1.2 activates strict `failure_<lowercase-crockford-ulid>` hash routes and both
`debrix://failure/<id>` URL forms, but the sidebar and Failure inbox remain
gated on FW1.3.

### 2026-07-23 — Trace links open a stable focused query

**Context:** Selecting a trace from a URL while Live polling remained active
left unrelated traces in the inbox and allowed the surrounding result set to
change underneath the linked trace. Logfire's link behavior demonstrated a
clearer inspection context.

**Decision:** Opening a trace through its hash route, custom `debrix://trace/`
link, external select event, or a Failure source link activates the exact SQL
predicate `trace_id = '<id>'`, pauses Live refresh, clears competing trace
filters, and sets a one-hour custom window centered on the trace start. Trace
hashes and custom links carry the window as RFC3339 `since` and `until` query
parameters; legacy links without them derive the same window from stored trace
evidence and replace the hash with its timestamped form. The SQL query remains
visible and removable. Selecting a row already in Traces preserves the user's
current filters and Live state while keeping its route shareable with the same
time parameters.

### 2026-07-23 — Failure inbox ships before the default-route cutover

**Context:** FW1.2 made individual Failures reopenable, but durable
investigations still disappeared from ordinary navigation after restart. The
older design staging held the sidebar entry until the full Failure workflow was
complete, which prevented FW1.3 from proving discovery and route cohesion.

**Decision:** FW1.3 makes **Failures** the first sidebar destination while
keeping Traces as the startup/default route until FW1.8. Shortcuts follow the
visible order: Failures, Traces, Tool Mocks, Connections, then Data & Capture.
The inbox defaults to Investigating + Paused, keeps status/owner filters
session-local, uses cursor pagination without polling, and lets direct Failure
links minimally broaden those filters. Explicit row choices push history;
automatic newest/filter selection replaces it. Desktop uses a split
list/receipt workspace, while narrow widths and 200% zoom use a one-pane receipt
with an accessible **Browse Failures** drawer. The FW1.2 receipt remains
read-only; immutable evidence inspection, notebook mutations, reproduction
history, and MCP access stay in their sequenced later phases.

### 2026-07-25 — Failure evidence reads only the immutable snapshot

**Context:** A promoted Failure must remain trustworthy after source-trace
re-ingestion, truncation, or deletion. Reusing live trace queries or the generic
payload reader inside the Failure workspace would silently cross that
immutability boundary.

**Decision:** FW1.4 renders trace timing, waterfall rows, attributes, events,
and Raw span records only from the validated `FailureDetail.snapshot`.
Recorded evidence never falls back to mutable trace rows, timeline buckets, or
polling. The Original investigation rail is explicitly **Recorded** with
neutral provenance styling and no mutation, mock, replay, branch, or
verification action.

Pinned payload bodies use the private read-only
`get_failure_payload_chunk` service/Tauri path. It requires a payload SHA owned
by the selected Failure, revalidates pin and blob byte/hash integrity, and
returns bounded UTF-8-safe chunks. An integrity failure blocks the entire
evidence workspace instead of rendering partially trusted content. This
command is not an SDK, plugin, or public MCP surface.

### 2026-07-25 — Failure notebooks autosave versioned Markdown with exact provenance

**Context:** Immutable evidence explains what was captured, but an investigation
also needs durable mutable reasoning that survives restart without silently
overwriting concurrent desktop work.

**Decision:** FW1.5 adds reloadable Evidence / Notebook views, with
`?view=notebook` as the canonical notebook query. Failure title and owner share
one serialized autosave queue, while each note, hypothesis, and experiment plan
uses its own optimistic-concurrency queue. Valid edits save after roughly 700 ms
or on blur; pending writes flush before navigation or window close, and invalid
or failed writes block the transition with Retry/Revert controls. Version
conflicts always preserve the local draft and require an explicit **Use latest**
or **Save my edit** choice. Background autosave never changes an active artifact
editor into preview mode: newly created notes, hypotheses, and experiment plans
remain editable after persistence until the user chooses **Done**. An untouched
blank draft may still be discarded when abandoned.

Artifact text remains normalized Markdown source in the existing versioned
records. Notebook previews render safe CommonMark/GFM without raw HTML, remote
images, or interactive task-list controls; HTTP(S) links open externally only
after user activation. Activity remains append-only, presents the trusted actor
and exact sequence/subject metadata, and exposes the complete unrendered
before/after values, including deleted content. Dismissed Failures remain
editable. These commands stay private to Tauri; FW1.5 adds no SDK, plugin, or
MCP surface.

### 2026-07-25 — Failure reproductions replay only frozen evidence

**Context:** A durable Failure must remain reproducible after its mutable source
trace is re-ingested or deleted, and result association must never guess which
concurrent trace consumed a replay tape.

**Decision:** FW1.6 adds durable Failure-owned reproduction attempts with the
explicit lifecycle Armed → Running → Completed, Cancelled, or Failed.
Completion means only that the frozen tape was consumed; an errored result trace
is still Completed and no reproduction implies a branch, fix, verification, or
regression. Starting builds the tape exclusively from the validated immutable
snapshot and Failure-pinned blobs, works while the Failure is Dismissed or its
source trace is gone, advances `lastActivityAt` without incrementing
`Failure.version`, and records every lifecycle transition in append-only
activity.

Failure-linked mock-resolution requests carry the current lowercase OTel trace
ID from `debrix-sdk`. The first valid consuming trace binds the attempt; other
trace IDs pass through, and older SDK requests without a trace ID fail the
attempt with upgrade guidance instead of using the standalone replay heuristic.
The result link survives mutable trace deletion, while availability controls
navigation. One app-level replay controller enforces the existing single global
active replay. The Reproductions tab and its Tauri operations remain private;
public replay MCP tools continue to cover standalone trace replay only, and
Failure MCP parity remains FW1.7.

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
Failures, Traces, Tool Mocks, Connections, Appearance, and Data & Capture. At
narrow desktop widths the sidebar collapses and evidence opens in a drawer.
Failures entered navigation with the FW1.3 inbox and became the startup/default
destination in FW1.8; “Promote to Failure” remains the bridge from the
standalone Traces run inbox. The landing layout and messaging remain unchanged,
but its investigation demo uses the same provenance and status tokens. The
authoritative detail lives in Notion → Brand → Design System.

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
after Failure Workspace + early access.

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
