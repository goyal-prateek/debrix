# Debrix real-agent demo

Three realistic, intentionally broken Python agents for demonstrating Debrix's
complete forensic loop:

1. understand the immutable failure evidence;
2. record falsifiable hypotheses;
3. change one captured boundary at a time;
4. inspect what changed downstream;
5. patch the real source; and
6. verify the patch in a managed run with exploratory overrides disabled.

Only the LLM calls leave the machine. Tools use deterministic local
service-shaped fixtures so the same hypotheses remain reproducible during a
live demo.

## Scenarios

| Scenario | Agent shape | Captured semantic defect | Outcome contract |
| --- | --- | --- | --- |
| `travel` | One multi-step planner | Resolved `FR` is dropped before destination search | `demo.travel.destination_count >= 1` |
| `incident` | Coordinator + change-context and telemetry subagents | 30 minutes is sent to logs as 30 seconds | `demo.incident.actionable == true` |
| `support` | Coordinator + three native tool-calling subagents | Currency minor units are rendered as whole euros | `demo.support.resolution == "auto_refund"` |

The defects are plausible data-contract errors, not syntax errors. Every
baseline reaches multiple real LLM/tool boundaries before its explicit outcome
check fails.

## Setup

Prerequisites:

- Debrix Desktop running (normally OTLP `:17418`, MCP `:17419`);
- the sibling `debrix-sdk` checkout in this workspace;
- Python 3.11+ and `uv`;
- an OpenRouter key and an explicitly pinned model.

The selected model must support OpenAI-compatible function tool calling. The
support demo sends native `tools` and `tool_choice: "auto"` fields and does not
fall back to prompt-simulated tool selection.

```bash
cd debrix-app/examples/real-agent-demo
uv sync --group dev
cp .env.example .env
```

Fill in only the ignored `.env`:

```dotenv
OPENROUTER_API_KEY=sk-or-...
DEBRIX_DEMO_MODEL=your/provider-model
OPENROUTER_BASE_URL=https://openrouter.ai/api/v1
DEBRIX_MCP_URL=http://127.0.0.1:17419/mcp
```

Exported variables take precedence over `.env`. The demo has no stub or
provider fallback: a missing key/model is a setup error, and changing the model
between the baseline and experiment invalidates the rehearsal.

## Run a baseline

Each committed scenario is intentionally broken and exits `1` after recording
an ERROR root span. Provider/configuration failures exit `2`.

```bash
uv run debrix-real-demo run travel
uv run debrix-real-demo run incident
uv run debrix-real-demo run support
```

Run one scenario at a time. Debrix permits one active controlled execution or
managed verification globally.

## Desktop walkthrough

For each scenario:

1. Run its baseline command.
2. Open **Traces**, select the failed root agent, and promote it to a Failure.
3. In **Evidence**, inspect the named LLM/tool boundaries before forming a
   conclusion.
4. Open **Investigation** and add the scenario's first hypothesis and expected
   effect below.
5. In **Experiments**, preview boundaries, select them in the documented
   recorded order, and arm the session.
6. Run the same baseline command again. Continue the earlier boundaries with
   **Recorded**, apply exactly one **Edited** value, and let everything after
   the edit run Live.
7. Promote the completed single-edit session as a Controlled branch. Record
   only the bounded finding below.
8. Repeat the second experiment from Original rather than mutating or nesting
   the first diagnostic branch.
9. Inspect the named source function and apply the real patch.
10. In **Verify fix**, define the exact trace predicate, record the actual
    source change, arm verification, and run the copied one-line environment
    command with the same `uv run debrix-real-demo run <scenario>` entrypoint.
11. Evaluate the frozen trace predicate. Only the resulting immutable receipt
    may be called Fixed. Generate the documented regression recipe.

### Travel planner

Evidence to notice:

- `extract_trip_requirements` returns France;
- `resolve_country_code` returns `FR`;
- `search_destinations` receives `country_code: ""` and returns `[]`;
- `compose_itinerary` receives no candidates.

Experiment 1 — downstream path:

- Hypothesis: the itinerary path works with a valid destination row.
- Keep `extract_trip_requirements` model output and
  `resolve_country_code` result Recorded.
- Edit the complete `search_destinations` result envelope's value to:

```json
[
  {
    "destination_id": "paris-fr",
    "city": "Paris",
    "country_code": "FR",
    "estimated_total_eur": 640
  }
]
```

- Bounded finding: downstream itinerary construction works with valid
  destination data; this does not explain why live search returned no rows.

Experiment 2 — live input:

- Hypothesis: country resolution succeeds but its result is dropped before
  search.
- Keep the earlier LLM and resolver result Recorded.
- Edit only `search_destinations.country_code` from `""` to `"FR"` and invoke
  the live tool.
- Bounded finding: the live tool returns eligible destinations with its
  existing `country_code` field, locating the fault boundary at request
  construction.

Real patch:

- Inspect `build_destination_search_input` in
  `src/debrix_real_demo/travel.py`.
- Forward `resolved_country_code` into the existing `country_code` field.
- Actual-change summary: **Forward the resolved ISO code into destination
  search**.
- Regression: `travel_destination_not_empty`.

### Incident triage

Evidence to notice:

- `plan_incident_investigation` returns `lookback_minutes: 30`;
- the change-context subagent finds the recent tax deployment and enabled flag;
- `query_error_logs` receives `lookback_seconds: 30`, excluding an error from
  12 minutes ago;
- `synthesize_incident_diagnosis` has no telemetry evidence.

Experiment 1 — downstream diagnosis:

- Keep the planner, deployment, and flag results Recorded.
- Edit the complete `query_error_logs` result value to:

```json
[
  {
    "event_id": "log-checkout-1042",
    "service": "checkout",
    "age_seconds": 720,
    "error_code": "TAX_RULE_TIMEOUT",
    "feature_flag": "checkout_tax_v2"
  }
]
```

- Bounded finding: downstream diagnosis correlates the supplied error with the
  flag; this does not explain why the live query missed it.

Experiment 2 — live telemetry window:

- Keep the planner, deployment, and flag results Recorded.
- Edit only `query_error_logs.lookback_seconds` from `30` to `1800`.
- Bounded finding: the same live service returns the recorded error at 1800
  seconds, locating a unit mismatch at the telemetry input.

Real patch:

- Inspect `build_telemetry_query` in
  `src/debrix_real_demo/incident.py`.
- Convert `lookback_minutes` to seconds before calling the telemetry subagent.
- Actual-change summary: **Convert investigation lookback minutes to
  seconds**.
- Regression: `checkout_incident_evidence_window`.

### Support resolution

Evidence to notice:

- each billing, account, and policy subagent emits a native `tool_calls`
  object, invokes the selected local tool, and interprets the matching
  `role: tool` result in a second LLM call;
- billing returns two `amount_minor: 12999` charges;
- the DE duplicate-charge policy allows automatic refunds through EUR 500;
- the coordinator's complete request messages render each charge as
  `EUR 12999.00`;
- `decide_support_resolution` returns `manual_review`.

Experiment 1 — accepted output:

- Keep classification plus every subagent tool-selection, tool-result, and
  interpretation boundary Recorded.
- Edit the complete `decide_support_resolution` model-output content so
  `resolution` is `auto_refund`, preserving the recorded model/usage keys.
- Bounded finding: the host accepts that action, but overriding an answer says
  nothing about why the live model selected manual review.

Experiment 2 — live request:

- Keep classification plus every billing, account, and policy LLM/tool
  boundary Recorded.
- Edit only the complete LLM message text from `EUR 12999.00` to
  `EUR 129.99`; preserve every key and role.
- Bounded finding: correcting only the amount text changes the live decision,
  locating the fault boundary in evidence formatting.

Real patch:

- Inspect `format_charge_amount` in
  `src/debrix_real_demo/support.py`.
- Convert minor units to major units with `Decimal` division by `100`.
- Actual-change summary: **Convert billing minor units before building LLM
  context**.
- Regression: `duplicate_charge_auto_refund`.

## Scripted MCP rehearsal

The controller uses the official Python MCP client. It launches the
project-owned command, but Debrix itself never does. It matches boundaries by
operation kind/name/boundary kind rather than persisting opaque span IDs.

Investigate:

```bash
uv run debrix-real-demo rehearse travel investigate
uv run debrix-real-demo rehearse incident investigate
uv run debrix-real-demo rehearse support investigate
```

The command captures/promotes the baseline, records hypotheses and experiment
plans, runs both single-edit experiments, promotes Controlled branches,
records diagnostic assessments/findings, and prints the Failure ID plus source
patch target. It never edits source.

After applying the real patch:

```bash
uv run debrix-real-demo rehearse travel verify --failure-id failure_...
```

The verifier records the trace predicate and actual change, arms a managed
attempt, passes the one-time environment directly to the child process without
printing or persisting it, evaluates the frozen trace, and generates the
regression. A failed predicate remains durable evidence and creates no Fixed
proof or regression.

## Coding-agent prompts

Install/connect the public Debrix plugin, then use a prompt like:

> Use the Debrix debugging workflow for the latest failed
> `incident_triage_coordinator` trace. Promote it if needed. Read immutable
> evidence before writing hypotheses. Run the two documented single-edit
> experiments from Original, keeping earlier boundaries Recorded. Compare and
> record bounded findings without calling either branch a fix. Then inspect
> `build_telemetry_query`, apply the smallest evidence-supported source patch,
> record the actual change, and complete no-override trace-predicate
> verification. Never print or persist the verification token.

Replace the agent/function names with the corresponding travel or support
entries above. The coding agent should re-read current versions after any
conflict and must not overwrite concurrent investigation state.

## Tests

All tests are offline. A deterministic fake model proves the expected broken
and corrected behavior without exposing a hidden fixed-mode CLI.

```bash
uv run pytest
uv run ruff check src tests
uv build
```

## Resetting a rehearsal

The controller never resets source. After preserving any patch you want to
keep, restore only the scenario module you edited through version control, then
start with a fresh baseline run. Never discard unrelated workspace changes.

## Troubleshooting

- **Exit 2 before a trace:** fix the key, pinned model, OpenRouter credits, or
  endpoint. Do not promote setup failures as product Failures.
- **Tool-call response missing:** use a pinned OpenRouter model that supports
  native function tools. The demo rejects text pretending to be a tool call.
- **Baseline unexpectedly passes:** the real source patch is still present;
  restore the intentional demo baseline before investigating.
- **No fresh failed trace:** confirm Desktop/OTLP is running and the root agent
  name matches the scenario table.
- **Experiment conflict:** inspect `get_failure_workflow` and the active
  experiment. Debrix allows only one controlled execution globally.
- **Invalid edit:** submit the complete recorded envelope, preserve object keys,
  message roles, and JSON value types.
- **Lost verification response/token:** inspect and cancel the durable attempt,
  then arm a new one. No read can reconstruct the token.
