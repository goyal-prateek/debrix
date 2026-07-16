#!/usr/bin/env python3
"""Intentional failure: bad tool arg → ERROR spans for filter / Phase 2 demos.

Prerequisites: Debrix desktop app running (OTLP on :4318).

    cd examples/basic-agent
    uv sync
    uv run python fail_run.py
"""

from __future__ import annotations

from debrix import configure

from basic_agent.failing import run_failing_agent


def main() -> None:
    provider = configure(batch=False, service_name="basic-agent")
    query = "This run should fail on purpose"
    print(f"query: {query}", flush=True)
    try:
        run_failing_agent(query)
    except KeyError as exc:
        print(f"expected failure: {exc}", flush=True)
    finally:
        provider.force_flush(timeout_millis=5_000)
    print("done — in Debrix, enable Failed only to find this trace", flush=True)


if __name__ == "__main__":
    main()
