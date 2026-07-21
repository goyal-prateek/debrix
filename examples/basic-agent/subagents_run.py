#!/usr/bin/env python3
"""Nested-agent demo: coordinator → sub-agents → tools → LLM.

Prerequisites: Debrix desktop app running (OTLP on :17418).

    cd examples/basic-agent
    uv run python subagents_run.py
"""

from __future__ import annotations

from debrix import configure, force_flush

from basic_agent.subagents import run_coordinator_agent


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    query = "How does the Debrix waterfall represent delegated work?"
    print(f"query: {query}", flush=True)
    answer = run_coordinator_agent(query)
    print(f"answer: {answer}", flush=True)
    force_flush(timeout_millis=10_000)
    print(
        "done — open the latest trace to inspect both sub-agent branches",
        flush=True,
    )


if __name__ == "__main__":
    main()
