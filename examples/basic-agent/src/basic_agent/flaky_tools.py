"""Flaky local tools for the Phase 4 Deterministic Replay demo.

``unstable_lookup`` returns different facts on successive calls in-process so a
live re-run diverges — unless Debrix Replay feeds the recorded tape.
"""

from __future__ import annotations

from debrix import trace_tool

_CALLS = 0

_FACTS_A = {
    "otlp": "OTLP fact A — first call (flaky path).",
    "debrix": "Debrix is a local-first AI agent debugger for macOS.",
}
_FACTS_B = {
    "otlp": "OTLP fact B — second call (different from A).",
    "debrix": "Debrix is a local-first AI agent debugger for macOS.",
}


@trace_tool(name="unstable_lookup")
def unstable_lookup(topic: str) -> str:
    """Look up a fact that changes on the second in-process call for ``otlp``."""
    global _CALLS
    _CALLS += 1
    key = topic.strip().lower()
    table = _FACTS_A if _CALLS == 1 else _FACTS_B
    if key not in table:
        raise KeyError(f"unknown topic: {topic!r}")
    return table[key]


def reset_flaky_state() -> None:
    """Reset call counter (tests / multiple script runs in one process)."""
    global _CALLS
    _CALLS = 0
