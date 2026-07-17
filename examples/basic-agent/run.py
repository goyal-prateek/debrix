#!/usr/bin/env python3
"""Happy-path demo: instrumented agent → Debrix waterfall.

Prerequisites: Debrix desktop app running (OTLP on :17418).

    cd examples/basic-agent
    uv sync
    uv run python run.py
"""

from __future__ import annotations

from debrix import configure, force_flush

from basic_agent.agent import run_agent


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    query = "What is Debrix and how does the OTLP waterfall work?"
    print(f"query: {query}")
    answer = run_agent(query)
    print(f"answer: {answer}")
    # Flush OTLP spans *and* conversation payload uploads (blob_ref alone is not enough).
    force_flush(timeout_millis=10_000)
    print("done — open Debrix and select the research_agent trace")


if __name__ == "__main__":
    main()
