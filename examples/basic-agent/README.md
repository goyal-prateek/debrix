# basic-agent

Polished local demo agent for Debrix Traces and the Failure Workspace.

Uses `@trace_agent` / `@trace_tool`, a shared `complete()` helper with
`record_messages` / `record_response`, and an intentional failure path for
failed-trace promotion, notebook, and reproduction demos.

## Prerequisites

1. Debrix desktop app running (`cd apps/desktop && pnpm tauri dev`)
2. Sibling [`debrix-sdk`](https://github.com/goyal-prateek/debrix-sdk) checked out next to this repo (workspace layout)
3. [uv](https://docs.astral.sh/uv/)

## Setup

```bash
cd examples/basic-agent
uv sync   # editable path → ../../../debrix-sdk
```

## Happy path (stub LLM)

No API key required — `complete()` uses a deterministic stub:

```bash
uv run python run.py
```

Then in Debrix: select the `research_agent` trace → nested agent / tool / llm
spans → open the `complete` span to see recorded messages.

## Optional live LLM

**OpenRouter** (default model: zero-cost `openrouter/free`):

```bash
export OPENROUTER_API_KEY=sk-or-...
# optional:
# export DEBRIX_DEMO_MODEL=openrouter/free
# export DEBRIX_DEMO_MODEL=google/gemini-2.5-flash  # paid — needs credits
uv run python run.py
```

**Google Gemini** (OpenAI-compatible endpoint):

```bash
export GEMINI_API_KEY=...
# optional: export DEBRIX_GEMINI_MODEL=gemini-2.5-flash
uv run python run.py
```

If OpenRouter returns **402** (no credits), `complete()` falls back to Gemini
when `GEMINI_API_KEY` is set, otherwise to the stub, so the Observe waterfall
still completes.

## Failure path (tool crash)

Produces a trace with ERROR status (bad `lookup` topic):

```bash
uv run python fail_run.py
```

In Debrix, open **Traces** (⌘2), enable **Failed only**, and promote the run
to a durable Failure.

## Replayable error result

Produces an ERROR trace after a tool output has been recorded, so it can prove
that tape exhaustion means a completed reproduction even when the result trace
is errored:

```bash
uv run python replay_error_run.py
```

Promote the first run, arm a Tools-only reproduction, then run the same command
again. The attempt should finish **Completed**, never Failed or Verified.

## Sub-agents

Produces one nested trace where `coordinator_agent` delegates to
`research_subagent` and `calculation_subagent`. Each child agent owns its tool
call before the coordinator synthesizes their results with the stub LLM:

```bash
uv run python subagents_run.py
```

Open the latest trace in Debrix to inspect both sub-agent branches in the
waterfall. Select an agent span to inspect its captured arguments. No API key
is required.

## Tool Mocker chaos (Phase 3)

1. In Debrix → **Tool Mocks** (⌘3): mock `lookup` with match args `{"topic":"otlp"}`, mode **Timeout**
2. Run:

```bash
uv run python mock_chaos_run.py
```

Waterfall shows a mocked ERROR on `lookup(otlp)`, then a live fallback `lookup(debrix)`. Ask Cursor (Debrix MCP) to explain the recovery.

## Briefing agent (live LLM)

Needs `GEMINI_API_KEY` or `OPENROUTER_API_KEY`. Useful for Cursor + Debrix MCP
debugging when a run fails.

```bash
export GEMINI_API_KEY=...
uv run python briefing_run.py
```

## Layout

| Path | Role |
| ---- | ---- |
| `src/basic_agent/complete.py` | Shared LLM helper + message recording |
| `src/basic_agent/tools.py` | `@trace_tool` helpers (`lookup`, `add`) |
| `src/basic_agent/agent.py` | Happy-path `@trace_agent` |
| `src/basic_agent/failing.py` | Intentional tool-crash agent |
| `src/basic_agent/subagents.py` | Coordinator with two instrumented sub-agents |
| `src/basic_agent/briefing.py` | Product briefing agent (live LLM) |
| `run.py` / `fail_run.py` / `replay_error_run.py` / `subagents_run.py` / `briefing_run.py` / `mock_chaos_run.py` | CLI entrypoints |
