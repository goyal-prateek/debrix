"""Local tools instrumented with ``@trace_tool``."""

from __future__ import annotations

from debrix import trace_tool

_FACTS: dict[str, str] = {
    "debrix": "Debrix is a local-first AI agent debugger for macOS.",
    "otlp": "Debrix ingests traces over OTLP/HTTP on localhost:17418.",
    "waterfall": "The Observe UI shows nested agent / tool / llm spans.",
}


@trace_tool(name="lookup")
def lookup(topic: str) -> str:
    """Look up a canned fact for the demo agent."""
    key = topic.strip().lower()
    if key not in _FACTS:
        raise KeyError(f"unknown topic: {topic!r}")
    return _FACTS[key]


@trace_tool(name="add")
def add(a: int, b: int) -> int:
    """Simple arithmetic tool for nested span demos."""
    return a + b
