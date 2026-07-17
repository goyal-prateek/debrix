#!/usr/bin/env python3
"""Intentional failure: bad tool arg → ERROR spans for filter / Phase 2 demos.

Prerequisites: Debrix desktop app running (OTLP on :17418).

    cd examples/basic-agent
    uv sync
    uv run python fail_run.py
"""

from __future__ import annotations

from debrix import configure, force_flush

from basic_agent.failing import run_failing_agent


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    query = "This run should fail on purpose"
    print(f"query: {query}", flush=True)
    try:
        run_failing_agent(query)
    except KeyError as exc:
        print(f"expected failure: {exc}", flush=True)
    finally:
        force_flush(timeout_millis=10_000)
    print(
        "done — in Debrix enable Failed only, or ask Cursor via MCP: "
        "get_latest_failed_trace",
        flush=True,
    )


if __name__ == "__main__":
    main()
