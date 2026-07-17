#!/usr/bin/env python3
"""Run the product briefing agent (needs a live LLM API key).

Prerequisites:
  - Debrix desktop app running (OTLP on :17418)
  - GEMINI_API_KEY or OPENROUTER_API_KEY set

    cd examples/basic-agent
    uv sync
    export GEMINI_API_KEY=...
    uv run python briefing_run.py
"""

from __future__ import annotations

from debrix import configure, force_flush

from basic_agent.briefing import run_briefing_agent


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    query = "What is Debrix?"
    print(f"query: {query}", flush=True)
    try:
        answer = run_briefing_agent(query)
        print(f"answer: {answer}", flush=True)
    except (ValueError, RuntimeError) as exc:
        print(f"failed: {exc}", flush=True)
    finally:
        force_flush(timeout_millis=10_000)
    print("done — open Debrix or ask Cursor about briefing_agent", flush=True)


if __name__ == "__main__":
    main()
