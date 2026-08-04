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

- Private paths: `examples/real-agent-demo/…`, `apps/desktop/…`, Notion Knowledge Base URLs/content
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

### GitHub change control (mandatory)

- **Never push commits directly to `main`.** Every repository change must be
  made on a short-lived branch and merged through a pull request targeting
  `main`. This includes dependency fixes, version bumps, release preparation,
  hotfixes, documentation, workflow changes, and changes requested while a
  release is in progress.
- Do not treat permission to release, tag, deploy, or "continue" as permission
  to bypass the pull-request requirement. If release preparation discovers a
  required code or metadata change, stop, raise a PR, and wait for it to merge.
- Create release tags only after the release-preparation PR is merged, required
  `main` checks are green, and the local tag target exactly matches the intended
  commit already present on `origin/main`.
- Never move, replace, or force-push a release tag. If a tagged release needs a
  code change, prepare a new version through another PR and create a new tag
  after merge.

## Decision log

### 2026-08-04 — Every change reaches main through a pull request

**Context:** Desktop `0.1.2` release preparation found a dependency-audit
failure after the analytics PR had merged. The dependency remediation and
version bump were pushed directly to `main` before the release tag, bypassing
the repository review boundary even though the resulting build passed all
checks.

**Decision:** Direct pushes to `main` are prohibited for all changes, including
release blockers, hotfixes, dependency remediation, and version bumps. Release
authorization does not override this rule. All changes use a short-lived branch
and PR; tags are created only from the reviewed commit after it is merged to
`origin/main` and required checks pass.

### 2026-08-04 — Private invitations verify before desktop installation

**Context:** The invitation page previously told a new recipient to install
and open Debrix before verifying an email. The unclaimed desktop then displayed
the returning-account email form; its enumeration-safe request could not send
an OTP until the browser had claimed the invitation, forcing an unexplained
browser → app → browser → app loop.

**Decision:** New-recipient activation is one browser-owned sequence: verify
the email and claim the invitation first, download and install the published
build second, then open Debrix through a fresh two-minute one-time handoff. A
claimed invitation's scoped HttpOnly browser session may download its installer
and mint handoffs for its own claim while that browser session remains valid.
The desktop email-code form remains available for returning, already-verified
accounts and must say so explicitly. Existing probe and authentication APIs
remain backward compatible, but the invitation UI no longer launches an
unclaimed app merely to prove installation.

### 2026-08-04 — Ad-hoc desktop releases include a scoped Terminal fallback

**Context:** The private Apple Silicon cohort must be able to install Debrix
before Developer ID membership and notarization are available. The release
pipeline already produces and verifies an ad-hoc-signed DMG, but macOS can
quarantine the downloaded app and the invitation flow previously mentioned
only the System Settings override.

**Decision:** A reviewed `ADHOC` release may be published to the private cohort
without an Apple Developer account. Invitation and installer-recovery pages
show a copyable Terminal fallback only for ad-hoc releases, after the user has
dragged Debrix into Applications and checked the published SHA-256. The command
removes `com.apple.quarantine` only from `/Applications/Debrix.app` and then
opens that app. Debrix must never instruct users to disable Gatekeeper or SIP
globally. Developer ID releases continue to use the normal launch path without
this fallback.

### 2026-08-02 — Landing hero leads with the verified-fix outcome

**Context:** The category-led hero repeated “debugger” without first naming the
engineer's desired outcome, while the investigation visual already explains the
mechanism. The public identity and homepage SEO still need to establish Debrix
as an AI agent debugger.

**Decision:** Keep **“the interactive debugger for AI agents”** as the public
identity and category language, but lead the homepage hero with **“Turn one
failed run into a verified fix.”** The eyebrow names the category as **“agent
debugger,”** and the support line explicitly names a failed agent run before
describing multiple controlled branches and real-fix verification. Keep the
waitlist CTA and existing claim discipline unchanged.

### 2026-07-31 — Admin portal uses sidebar navigation and one in-memory session gate

**Context:** The cohort-operations portal placed Invitations, Waitlist, and
Administrators in a top tab bar. Its pathless authenticated route also discarded
the React Query session result immediately, so ordinary child-route navigation
could call `/auth/session` again and replace the workspace with a full-screen
verification state even though every protected API request already revalidates
Supabase identity and Mongo authorization.

**Decision:** Use the shared Debrix collapsible labelled sidebar pattern for the
admin portal, with Appearance, identity, role, and sign-out in its footer and a
focus-managed drawer below 48rem. Validate `/auth/session` once on cold protected
entry, cache only its non-secret response in memory through `expiresAt`, seed the
cache from session-issuing authentication responses, and reuse it across client
route changes. Protected `401` or `ADMIN_ACCESS_REQUIRED` responses end the
session; `ADMIN_OWNER_REQUIRED` refreshes role state. Backend authorization for
every protected request, HttpOnly cookie handling, route URLs, and public-route
boundaries remain unchanged.

### 2026-07-28 — Landing SEO uses one category page and a focused guide cluster

**Context:** The homepage is newly indexed for “AI agent debugger,” but the
site exposed only `/` and `/about`. Creating a second category page would
compete with the homepage, while narrower tool-call and replay/tracing searches
need useful, crawlable explanations. A dedicated early-access destination is
also useful for branded discovery and conversion.

**Decision:** Keep `/` as the only “AI agent debugger” category page. Add a
static `/guides` hub, separate tool-call and replay/tracing guides, and an
indexable `/early-access` page. Every route must carry unique metadata,
canonical and social tags, appropriate JSON-LD, sitemap coverage, and
server-rendered content; generated SEO contracts run in CI and the tag-only
release workflow. Keep early access a branded conversion page rather than a
generic keyword target. Defer LangGraph and OpenAI guide pages until native
public adapters and documentation ship, then publish separate framework pages
instead of implying integrations through generic manual instrumentation.

### 2026-07-27 — Traces no longer starts standalone replay

**Context:** Guided Failure experiments now own the debugging workflow and use
recorded prefix execution internally to reach selected breakpoints. A separate
Replay action on an arbitrary trace duplicated that workflow and made it
unclear whether the engineer should create a Failure or start replay.

**Decision:** Remove the standalone Replay launcher from Traces. Preserve the
replay engine, historical replay provenance, active-session visibility, and
Failure-owned reproduction/experiment behavior because controlled execution
still depends on them.

### 2026-07-26 — FW v2.1 uses guided multi-breakpoint experiment sessions

**Context:** The five-tab Failure Workspace exposed Debrix’s storage model
instead of the engineer’s job, required users to manage one breakpoint branch
at a time, and made the verification launch context easy to misuse across
shells. Complex agents also need to inspect and edit more than one captured
boundary during a single run, including Tool/MCP values, messages, model
request fields, and model output.

**Decision:** The canonical workspace has three always-reachable stages:
Evidence, Experiments, and Verify fix. Notebook is a global Investigation
drawer; unchanged reproductions and immutable branch lineage live inside
Experiments. Legacy deep links redirect into the matching canonical stage and
context.

Experiments are durable sessions that select one or more captured Original or
parent-branch boundaries, pause in recorded order, and record unchanged,
edited, or skipped outcomes. A completed zero-edit session is an unchanged
reproduction. Promotion is immutable and idempotent: one edit creates a
Controlled branch with the existing single-intervention causal guarantee;
multiple edits create a Compound branch whose comparison describes only the
combined result. Completed branches can parent later sessions, so nesting does
not mutate history. Existing branch and control APIs remain additive
compatibility surfaces.

Verification accepts the engineer’s existing command only in volatile UI
state and copies one fish/zsh-compatible `env ... <command>` invocation.
Debrix never saves or executes the command. The public MCP workflow mirrors
Evidence → Experiments → Verify fix without exposing verification secrets from
workflow inspection.

### 2026-07-26 — Schema v13 repairs pre-contract FW2 branch databases

**Context:** An intermediate FW2 desktop build created `branch_attempts`
without the later-required non-null `prefix_cursor` column while already
recording migration v10. Fresh databases and the accepted v10 migration were
correct, but reopening one of those intermediate local databases left branch
creation available and made the first arm fail at `read_branch_attempt`.

**Decision:** Migration v13 conditionally adds `prefix_cursor INTEGER NOT NULL
DEFAULT 0 CHECK (prefix_cursor >= 0)` when it is absent, then records the
migration atomically. It is idempotent, preserves existing branch data, and
also repairs a database whose v13 marker and physical column drift apart. The
legacy-schema regression test removes the column from a migrated file, reopens
it, and proves the exact definition is restored. Final Rust evidence after the
repair is 199 tests plus strict Clippy, rustfmt, release compilation, and a
successful arm against the affected real database.

### 2026-07-26 — FW v3 acceptance closes the local forensic loop

**Context:** FW3.0–FW3.7 delivered the contract, durable services, managed SDK
channel, all five validators, Fixed proof, regressions, the Verification
workspace, and Desktop/MCP parity. Version completion still required one
current acceptance pass across production adapters, the packaged SDK, the
release app, browser accessibility, restart persistence, and every deferred
scope row.

**Decision:** FW v3 is complete. The final acceptance baseline is 198 Rust
tests, 137 Desktop tests, and 112 SDK tests, with strict Clippy/rustfmt,
production web and Tauri app builds, a fresh Python sdist/wheel install smoke
test, plugin/public-surface validation, and clean cross-repository diff checks.
The real release app and local MCP exercised one durable Failure through
contract/change authoring, a user-invoked no-override run, Fixed proof, restart,
regression generation, a second external run, and recurrence without rewriting
the historical Fixed receipt. Final browser review covered wide/narrow,
light/dark, reduced motion, keyboard dialog recovery, live-region semantics,
partial-read failure, and horizontal overflow.

All 18 Deferred Scope Register rows were reviewed. Eight previously picked-up
rows remain completed evidence; four distribution-safety rows move to Gate,
five interoperability rows move to Interop/v4+, and Failure tags remain
Unscheduled pending demonstrated retrieval failure. No signing, publishing,
deployment, analytics, authenticated identity, remote configuration, or public
desktop distribution is implied by FW v3 completion. Gate is the next active
planning stage.

Completion plan and evidence:
[FW3.8 — FW v3 Acceptance and Release Readiness](https://app.notion.com/p/3a93f7be0f4d810bbcdbf2ba2bfc22d8).

### 2026-07-26 — FW v3 verifies the real change through a managed no-override run

**Context:** FW v2 can prove that a controlled Recorded/Edited/Live branch
narrows the fault boundary, but a diagnostic pass still contains exploratory
control and cannot prove that the underlying project change fixes the original
scenario. FW v3 needs user-owned success criteria, actual-change linkage,
no-override evidence, a guarded Fixed transition, and a rerunnable regression
without turning Debrix into an arbitrary command runner.

**Decision:** The accepted
[FW3.0 contract](https://app.notion.com/p/3a93f7be0f4d8182a51ee332b2305715)
introduces immutable outcome-contract and actual-change revisions. A
verification attempt pins both revisions and the original Failure evidence.
The user or coding agent continues to invoke the existing project; Debrix does
not execute arbitrary tests, state checks, judges, or agent commands. Debrix
may evaluate only a closed, versioned trace-predicate definition against
immutable evidence. Other validators submit typed, attributed result evidence.

Managed verification uses a separate `debrix.verification.v1` SDK path. One
globally active attempt binds one authenticated trace, bypasses Tool Mocker,
replay, and controlled-branch resolution before they can influence execution,
and fails closed after binding. The resulting trace must pass an immutable
no-override audit. `verified` is evidence, not a generic Failure lifecycle
state. Generic status writes continue to reject `fixed`; only an atomic
verification-service transaction may set a Failure to Fixed after a passing
current-revision fix-verification attempt. Regressions derive only from that
proof and rerun through the same user-invoked no-override path.

Desktop, MCP, local verification HTTP, and OTLP finalization share the same
Rust services. The sequential phases and exit gates live in the
[FW v3 delivery plan](https://app.notion.com/p/3a93f7be0f4d810dbe49d399902c36f6).

The first shipped evaluator is an explicit human verdict. Each evaluated
attempt has one immutable outcome result; an exact semantic retry returns the
same receipt and any changed second submission conflicts. A passing result
whose pinned contract or actual-change revision is stale remains durable but
cannot create a Fixed proof or change lifecycle. A current passing result,
attempt completion, Fixed transition, proof, and ordered activity commit
atomically. Reopening Fixed is explicit, preserves proof, and records
`failure_reopened`. The Desktop launch context is volatile and export-only;
Debrix never accepts or runs the project's command.

All five definition-v1 validators now share that atomic finalization kernel.
Deterministic-test and state-predicate results carry explicit
user/coding-agent execution provenance and must match the pinned project-owned
reference. Probabilistic-judge results carry the pinned model, ordered finite
scores, rubric digest, threshold, and sample count; Debrix derives complete
pass/fail from an arithmetic mean normalized to 12 decimal places, while a
short run with an explicit reason is inconclusive. The closed trace evaluator
supports exact case-sensitive attribute selection and typed
exists/not-exists/equality/containment/numeric comparisons over the immutable
verification snapshot. It stores at most 20 selected values plus the total
count and snapshot digest. Missing selector values are normal false evidence
outside `not_exists`; any selected incomparable value is inconclusive. Corrupt
definitions, snapshots, audits, or mismatched external evidence fail without
writes.

Regression generation now requires the immutable Fixed proof, its passing
current-compatible fix attempt, the original Failure snapshot, and the
verification snapshot. One regression is idempotently generated per source
attempt; changed initial recipes conflict. Project-owned recipe revisions pin
name, instructions, optional opaque entrypoint, execution owner, and bounded
provenance. Revision is optimistic and blocked by an active rerun. Archive is
terminal in FW v3 and preserves all evidence.

Each regression rerun pins its recipe revision in schema v12 and reuses the
same one-time `debrix.verification.v1` bindings and all five validators. Reruns
never create or replace Fixed proof, never rewrite Failure lifecycle, and do
not affect the fix-only outcome-contract state. Their separate recurrence
projection distinguishes active, passed, inconclusive, cancelled,
control-failed, current recurrence, and a failed historical recipe. Global
verification/replay/control exclusion still applies. Aggregate deletion
explicitly removes rerun children before the immutable regression FK cascade;
ordinary trace cleanup cannot erase recipes, snapshots, results, or history.
The Desktop exposes generation, immutable revision, rerun, bounded history,
and two-step terminal archive while remaining explicit that Debrix never
executes the stored project instructions.

FW3.6 makes Verification the fifth canonical reloadable Failure tab; Notebook
returns to mutable investigation state, reasoning artifacts, and Activity. The
Verification workspace derives a presentation-only narrative from the existing
Failure, branch, verification, proof, and regression read models. It adds no
persistence and never treats an exploratory branch as an actual change.

The narrative has two explicit lanes. Immutable Original evidence and
arbitrary-depth controlled branches are diagnostic; every branch retains
Recorded/Edited/Live provenance plus a text-labelled diagnostic result. A
visible boundary separates that lineage from the independently recorded
project-owned actual change, user/coding-agent-invoked no-override attempt,
validator and compatibility, immutable Fixed receipt, and derived regression
history. A stale pass remains historical evidence without a Fixed receipt, and
a failed regression shows recurrence while preserving historical Fixed proof
until the user explicitly reopens the Failure.

The semantic ordered/tree DOM is authoritative; restrained connectors are
decoration. Wide layouts use paired lanes, while narrow widths and 200% zoom
reflow the same nodes and actions vertically without horizontal overflow.
Branch-lineage reads fail independently from verification authoring/proof reads.
Loading, lost-token restart, terminal retry, corrupt/error, empty, stale, Fixed,
and recurrence states use non-color-only copy, visible keyboard focus, live
status, reduced motion, and the existing Debrix semantic tokens.

FW3.7 exposes that complete lifecycle to coding agents through 17 strict
snake_case MCP tools over the same `services::verification` functions used by
Tauri. The public surface covers aggregate/revision authoring, attempt
arm/inspect/finalize/cancel, all five validator paths, Fixed proof, regression
generation/revision/archive/rerun, and durable reads. `get_failure_link` accepts
all five canonical Failure views, including Verification; custom links and the
live `select-failure` event resolve the same route.

MCP mutations use trusted IDE-agent attribution. External
`execution_owner=coding_agent` or `user` records who ran project-owned
validation and never replaces the mutation actor. Outputs are snake_case while
Activity before/after snapshots and caller-owned provenance/metadata retain
their canonical or opaque keys.

Fix and regression starts are intentionally non-repeatable capabilities. Only
the successful launch response contains the token and exact environment; reads,
activity, errors, persisted public records, and restart never return it. A
duplicate/concurrent launch receives the existing structured verification
conflict. If the caller loses the response, it must inspect the durable attempt,
cancel with its current version, and start a new one. Debrix never reconstructs
the secret or executes the returned recipe/entrypoint. Cross-surface race tests
require one Desktop/MCP mutation winner with no partial revision drift.

### 2026-07-26 — FW v2 uses fail-closed SDK control and durable nested branches

**Context:** FW v1 can replay frozen Failure evidence, but the SDK resolver is
intentionally short-timeout/fail-open and completed reproductions do not create
editable or nestable experiment records. FW v2 requires a visible pause at
captured boundaries, safe recovery, durable provenance, a visual graph, and
full coding-agent control through MCP.

**Decision:** The accepted
[FW2.0 contract](https://app.notion.com/p/3a83f7be0f4d8112b505eacd38d147d7)
introduces versioned `debrix.control.v1` behavior separately from ordinary
Tool Mocker resolution. Before a trace binds, unmanaged mock/replay/live
behavior remains fail-open and unchanged. Once bound, SDK requests use stable
idempotency keys, wait durably, retry across desktop restart, and never silently
pass through, apply an edit, or resume. Explicit cancellation raises a typed
SDK exception; configured terminal expiry raises a distinct control-lost
exception. Sync and `asyncio` Python paths are mandatory, with one globally
active controlled attempt.

Branches are durable experiment definitions with attempt history. They may
descend from the immutable original or any completed parent branch whose result
was frozen into an integrity-checked immutable snapshot. Parentage is
same-Failure, immutable, depth-checked, and acyclic. Each branch has one
divergence boundary, zero or one edited value, explicit frozen constants, and
Recorded/Edited/Live provenance. Comparisons default to child versus parent and
also support child versus original. Diagnostic assessments and bounded findings
remain evidence-linked and must never use Fixed or Verified language.

Tauri, MCP, and the local SDK control adapter share the same Rust branch
services. MCP has full lifecycle parity so a coding agent can create, arm,
inspect waiting state, resolve, cancel, retry, inspect lineage/comparisons,
classify a diagnostic result, and maintain a bounded finding without opening
the desktop. The sequential delivery and exit gates live in the
[FW v2 tracker](https://app.notion.com/p/3a83f7be0f4d810bbfcacfd4720c69cc).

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

### 2026-07-30 — Admin portal is the primary Gate cohort-operations surface

**Context:** Publisher API and GitHub workflows could administer releases and
accounts, but waitlist follow-up and one-time invitation links needed one
auditable, operator-friendly surface without distributing publisher
credentials to a browser.

**Decision:** `apps/admin` is the private React operations portal hosted at
`admin.debrix.io`. `/login` is its sole public route; every present and future
application route is a child of TanStack Router's pathless `_authenticated`
layout, with a contract test enforcing that boundary. FastAPI owns Supabase
password verification, exact `debrix-admin` role checks on every protected
request, and opaque eight-hour cookie sessions. The portal keeps invitation
and waitlist operations separate, shows invitation secrets only in the
creation response, and records attributed append-only waitlist activity.

The portal is the primary cohort-operations surface. Existing publisher API,
CLI, and protected GitHub workflows remain emergency and automation
fallbacks. Production uses a separate private S3 bucket and CloudFront
distribution with OAC, `admin-v*` immutable releases, SPA fallback, noindex,
non-cacheable documents, immutable hashed assets, and strict security headers.

### 2026-07-31 — Admin authentication adds email proofs and recovery

**Context:** Password-only access left no self-service recovery path, while
Supabase’s stock confirmation emails redirected to an obsolete localhost URL
and exposed provider sessions to the browser.

**Decision:** Keep password sign-in and add email OTP plus one-click magic-link
sign-in. Add `/forgot-password`, `/auth/confirm`, and `/reset-password` as the
only additional public portal routes. Supabase remains a server-only proof
provider: URL fragments are captured and scrubbed synchronously before React
loads, retained only in memory, and exchanged for opaque Debrix cookies.
Every password, OTP, custom token-hash, and direct Supabase proof revalidates
the current exact `debrix-admin` role. Recovery uses a separate host-only,
HttpOnly, Secure, SameSite=Strict ten-minute cookie; completing it changes the
Supabase password, revokes all older Debrix admin sessions, consumes the
capability, and creates a fresh eight-hour session. Raw email addresses, codes,
passwords, links, provider credentials, and submitted token hashes never enter
logs, analytics, error reporting, or audit metadata.

### 2026-07-31 — Mongo owns administrator authorization

**Context:** Supabase `app_metadata.role` coupled authentication to Debrix
authorization and allowed a provider claim to decide portal access.

**Decision:** Supabase now supplies authentication proofs, stable subject,
verified normalized email, and provider ban state only. Ignore all Supabase
metadata and JWT authorization claims. Mongo `admin_principals` is the sole
source for the `debrix-admin` role, `OWNER | ADMIN` access level, and
`INVITED | ACTIVE | REVOKED` state. Every proof and protected request must
revalidate both subject and email against Mongo. Only the permanent owner sees
the protected `/administrators` route and may invite, resend, or revoke an
ordinary administrator; the owner cannot be revoked or transferred through the
portal. Invitation activation occurs on the first verified Supabase proof.
Revocation changes Mongo first, then invalidates Mongo-owned Gate sessions and
recovery capabilities without banning or deleting the Supabase identity.
Mongo/Supabase outages fail closed without destroying recoverable sessions.

### 2026-07-31 — Mongo owns all Debrix Gate state

**Context:** Direct Gate Postgres persistence duplicated infrastructure even
though the existing `python_engine` Mongo replica set already provides
transactions, conditional updates, and indexed uniqueness. Supabase is needed
for managed authentication, not as a second Debrix data store.

**Decision:** This supersedes every earlier Gate Postgres persistence decision.
All Debrix-owned release, policy, account, installation, session, invitation,
throttle, idempotency, replay-proof, recovery, and audit records live in
MongoDB `gate_*` collections. Supabase supplies authentication proofs only and
S3 supplies private artifacts only. Existing Gate state is intentionally reset;
Supabase identities, Mongo administrator principals/events and waitlist data,
and private S3 objects remain intact. There is no dual-write, compatibility
adapter, SQL migration, or legacy read path.

### 2026-07-31 — Transactional email branding uses the existing private admin CDN

**Context:** Supabase authentication and Resend early-access messages needed a
consistent Debrix identity, but email clients require an anonymously readable
HTTPS image and a public S3 bucket would weaken the existing hosting boundary.

**Decision:** Store versioned email-safe PNG assets under
`apps/admin/public/assets/email/` and serve them from `admin.debrix.io` through
the existing CloudFront distribution and private S3 OAC origin. Never overwrite
an asset version or make the bucket public. The provider template contract
lives under `apps/admin/email-templates/`, uses table layout plus inline styles
and system fonts, and keeps authentication code and link fallbacks together.
Supabase Magic-link/OTP, Reset-password, and Invite-user templates and the
published Resend `waitlist-confirmation` template share the same 64 px Debrix mark. Provider
preview, live delivery, image content type, immutable caching, and responsive
overflow are required before publication.

### 2026-07-30 — Gate 0–2 production-only desktop control plane

**Context:** Gate now has to support a private Apple Silicon cohort before an
Apple Developer membership exists, without adding a staging host or a second
backend process.

**Decision:** `python-engine/apps/www` owns
`/www/desktop-gate/v1`; the desktop talks only to
`https://api.debrix.io`, never directly to Supabase or S3. Supabase Gate
persistence is an optional, independently degraded dependency of the existing
`www` process. Releases are private S3 objects and follow
`DRAFT → PUBLISHED → REVOKED`; building never publishes.

The permanent desktop identity is `io.debrix.app`. Before SQLite opens, a
legacy-only `com.debrix.app` root is copied through SQLite's backup API,
payload hashes and `PRAGMA quick_check` are verified, and a temporary root is
atomically promoted. The legacy root is retained; when both roots exist the new
root is authoritative.

Release tags are `desktop-vX.Y.Z[-rc.N]` and Apple Silicon only. Tauri updater
Ed25519 signatures are mandatory. With no Apple secrets the whole bundle is
ad-hoc signed for the manually supported cohort; a complete secret set enables
Developer ID signing, hardened runtime, notarization, and stapling. Partial
Apple credentials fail. `DEBRIX_REQUIRE_DEVELOPER_ID` stays false until the
membership exists, then changes to true without application-code changes.

**Scope boundary:** Gate 0–2 fetches and caches compatibility policy but does
not block UI or download updates. Authentication, authenticated artifacts,
update UI/enforcement, device caps, and remaining product-hardening follow in
later Gate phases. Notion's Gate tracker remains the accepted traceability and
threat-model record.

### 2026-07-30 — Gate 3 server-owned identity and Keychain sessions

**Context:** The private desktop cohort needs replaceable invite authentication
on Supabase's free tier without exposing Supabase or long-lived credentials to
the webview.

**Decision:** Supabase Auth is a server-only identity-proof provider behind
`python-engine/apps/www`. The Gate backend generates and verifies six-digit
email OTPs, sends them with the existing Debrix Resend provider, and exchanges
successful proof for Debrix-owned opaque access/refresh credentials. Public
signup remains closed by the Gate account allowlist. Only token hashes persist
server-side; the desktop stores credentials only in macOS Keychain under
`io.debrix.app.desktop-gate`, and Tauri commands expose sanitized session state
instead of tokens.

Sessions use short-lived access credentials and rotating, renewable 30-day
refresh credentials. Replayed refresh credentials revoke the session. The
default active installation cap is 10 with publisher-controlled account,
installation, session, and per-account device-limit mutations. Release builds
enforce the invite login boundary; debug builds bypass it unless
`DEBRIX_GATE_ENABLE_IN_DEBUG=true`.

### 2026-07-30 — Private cohort access uses one-time browser and Rust capabilities

**Context:** Direct email allowlisting did not provide a safe recipient journey
for private installer distribution, email correction, or returning users, and
placing invitation or authentication secrets in query strings or the webview
would expose them to history, referrers, logs, and browser telemetry.

**Decision:** New cohort access starts at `https://debrix.io/invite#<secret>`.
The standalone noindex page scrubs the fragment before network I/O, exchanges
it for a 30-minute exact-origin HttpOnly cookie, and does not load telemetry or
third-party scripts. Opening or downloading never consumes the invitation.
Email OTP reserves it for ten minutes with at most three distinct corrections;
successful verification atomically creates one account, claims the link, and
issues a two-minute `debrix://auth/handoff#<code>`.

Probe and handoff fragments are handled only by Rust. Rust sends typed requests,
derives retry-stable opaque credentials, stores accepted credentials in macOS
Keychain, and exposes only sanitized authentication state to the webview.
Published private Gate DMGs are available through five-minute authorized links.
Claimed users recover the current installer and an optional fresh handoff at
the separate enumeration-safe `/recover` route; revoked accounts fail closed.
Raw invitation, browser, probe, OTP, handoff, access, and refresh values never
enter database rows, logs, audits, browser storage, or recipient-list APIs.

### 2026-07-30 — Gate 5 uses Rust-owned, consent-first personless analytics

**Context:** Gate requires product feedback before the first invitee, but the
desktop contains private forensic evidence and cannot permit a browser SDK,
autocapture, session replay, or free-form event properties to observe it.

**Decision:** Product analytics is default-off and requires a separate explicit
choice in Desktop Settings → Privacy. The webview may invoke only a closed,
typed Tauri event contract. Rust validates the event and coarse enum
properties, owns the bounded in-memory queue, and sends directly to PostHog US
Cloud over HTTPS. Provider delivery is best-effort and never affects product
state or local evidence.

Analytics uses a random analytics-only UUID created after consent. It is never
joined to the Gate installation, account, trace, failure, experiment, or
payload identities. Revocation stops new egress, invalidates queued events, and
deletes that UUID; re-grant creates a new one. Events set person-profile
processing false and GeoIP enrichment false. PostHog project settings discard
client IPs and disable web autocapture and session replay. The desktop ships no
PostHog browser SDK, `identify`, screen capture, click capture, DOM capture,
network capture, or persistent telemetry queue.

Only reviewed workflow milestones and coarse app/release/route/outcome/
duration/count dimensions are allowed. Prompts, evidence, tool activity,
payloads, database values, email, account/installation/forensic IDs, paths,
URLs, commands, SQL, tokens, and free-form errors are structurally
unrepresentable. The public PostHog project token is a protected GitHub
environment variable; management credentials never ship. The durable contract
and exit evidence live in the Notion Gate 5–6 plan.

### 2026-07-30 — Gate 6 uses separate consent and a closed crash-code channel

**Context:** Automatic crash SDKs can capture exception text, stack frames,
paths, requests, breadcrumbs, console output, browser state, and identity from
a desktop that contains private forensic evidence.

**Decision:** Crash reporting is default-off and has a choice independent from
product analytics. The webview can submit only closed error-code, component,
and severity enums. Rust constructs a fixed Sentry Store envelope containing a
random event ID, stable marker, app version, production environment, coarse
macOS label, release channel, and the three closed classifications. Arbitrary
messages, exception objects, stacks, variables, paths, URLs, requests, users,
attachments, diagnostics, breadcrumbs, and contexts are unrepresentable.

Debrix ships no Sentry browser or automatic-capture SDK. The transport supplies
a fixed non-routable IP sentinel because Sentry otherwise derives city-level
geography from the connection; hosted scrubbing reduces that sentinel to null.
A privacy-safe panic hook discards the dynamic panic payload and emits only
`DEBRIX_UNEXPECTED_PANIC` when consent is active. Reports use a bounded
in-memory queue, short HTTPS-only transport, one retry, and never affect local
evidence or product state. Revocation immediately rejects new reports and
invalidates queued work. A user-triggered diagnostic report exposes the exact
sanitized boundary. The public DSN is a protected GitHub environment variable;
no Sentry management token or source upload credential ships.

### 2026-08-04 — Gate 5–6 telemetry is default-on and account-identified

**Context:** The default-off personless rehearsal could not answer the cohort's
required lifecycle questions: exact trace ingestion, Failure promotion and
resolution, experiment attempts per Failure, reopen cycles, and attribution to
an invited account.

**Decision:** This supersedes the 30 July Gate 5–6 default-off/personless
decisions. Product analytics and sanitized crash reporting are enabled by
default with independent accessible opt-outs under Desktop Settings → Privacy.
Legacy `DENIED` values remain off; legacy `UNSET`, missing values, and new
installations migrate on. Onboarding contains Local data, Python SDK, IDE
connection, Diagnostics, and Ready only; a persisted legacy `CONSENT` step
resumes at Python SDK.

Gate session-token responses include normalized email. Rust stores it only
with account credentials in macOS Keychain and never exposes it to the webview.
PostHog uses Gate account ID as `distinct_id` and `$identify` with `$set_once`
email. Signed-out activity remains under installation ID as unattributed and is
never merged later. Sentry's closed user shape contains account ID, email, and
the non-routable IP sentinel only; Failure and installation IDs remain excluded.

Rust domain transactions append typed SQLite outbox rows for exact lifecycle
events. Deterministic `$insert_id` values deduplicate retries across restarts;
bounded backoff never blocks product state. The outbox has no forensic content,
and opt-out deletes pending analytics immediately. Exact Failure IDs are allowed
only on reviewed PostHog Failure lifecycle events. Trace/span IDs, prompts,
payloads, tool inputs/outputs, URLs, paths, free-form errors, and replay remain
structurally excluded. Hosted retention and deletion requests follow the public
privacy notice and the Debrix Product Lifecycle dashboard is the release view.
