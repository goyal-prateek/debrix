"""Intentional failure path for Phase 2 MCP / failed-trace demos."""

from __future__ import annotations

from debrix import trace_agent

from basic_agent.complete import complete
from basic_agent.tools import lookup


@trace_agent(name="research_agent")
def run_failing_agent(query: str) -> str:
    """Call a tool with a bad argument so the trace ends in ERROR."""
    lookup("debrix")
    return complete(
        [
            {"role": "system", "content": "You should never be reached."},
            {"role": "user", "content": query},
        ]
    )
