# basic-agent

Polished Phase 1 demo agent for Debrix Observe.

Uses `@trace_agent` / `@trace_tool`, a shared `complete()` helper with
`record_messages` / `record_response`, and an intentional failure path for
failed-trace demos (Phase 2 MCP).

## Prerequisites

1. Debrix desktop app running (`cd apps/desktop && pnpm tauri dev`)
2. [uv](https://docs.astral.sh/uv/)

## Setup

```bash
cd examples/basic-agent
uv sync
```

## Happy path (stub LLM)

No API key required — `complete()` uses a deterministic stub:

```bash
uv run python run.py
```

Then in Debrix: select the `research_agent` trace → nested agent / tool / llm
spans → open the `complete` span to see recorded messages.

## Optional live LLM

```bash
export OPENAI_API_KEY=sk-...
# optional:
# export OPENAI_BASE_URL=https://api.openai.com/v1
# export DEBRIX_DEMO_MODEL=gpt-4o-mini
uv run python run.py
```

## Failure path

Produces a trace with ERROR status (bad `lookup` topic):

```bash
uv run python fail_run.py
```

In Debrix, enable **Failed only** to filter to this run.

## Layout

| Path | Role |
| ---- | ---- |
| `src/basic_agent/complete.py` | Shared LLM helper + message recording |
| `src/basic_agent/tools.py` | `@trace_tool` helpers (`lookup`, `add`) |
| `src/basic_agent/agent.py` | Happy-path `@trace_agent` |
| `src/basic_agent/failing.py` | Intentional failure agent |
| `run.py` / `fail_run.py` | CLI entrypoints |
