#!/usr/bin/env python3
"""Replayable error fixture: record a tool output, then fail the agent.

Run once to create the source trace. Promote that trace, arm a Tools-only
Failure reproduction, then run this script again. The deterministic tape is
consumed before the agent raises, so the reproduction completes with an
OTel-error result trace.
"""

from __future__ import annotations

from debrix import configure, force_flush, trace_agent

from basic_agent.tools import lookup


@trace_agent(name="replay_error_agent")
def run_replay_error_agent() -> None:
    lookup("otlp")
    raise RuntimeError("expected failure after recorded tool output")


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    try:
        run_replay_error_agent()
    except RuntimeError as exc:
        print(f"expected failure: {exc}", flush=True)
    finally:
        force_flush(timeout_millis=10_000)
    print(
        "done — promote replay_error_agent or use it as an armed reproduction",
        flush=True,
    )


if __name__ == "__main__":
    main()
