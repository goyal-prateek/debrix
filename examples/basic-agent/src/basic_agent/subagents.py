"""Coordinator agent with two instrumented sub-agent boundaries."""

from __future__ import annotations

from debrix import trace_agent

from basic_agent.complete import complete
from basic_agent.tools import add, lookup


@trace_agent(name="research_subagent")
def research_subagent(topic: str) -> str:
    """Collect one fact for the coordinator."""
    return lookup(topic)


@trace_agent(name="calculation_subagent")
def calculation_subagent(a: int, b: int) -> int:
    """Calculate one value for the coordinator."""
    return add(a, b)


@trace_agent(name="coordinator_agent")
def run_coordinator_agent(query: str) -> str:
    """Delegate work to two sub-agents, then synthesize their results."""
    fact = research_subagent("waterfall")
    total = calculation_subagent(8, 13)

    messages = [
        {
            "role": "system",
            "content": (
                "You coordinate specialist agents. Summarize their results "
                "in one concise answer."
            ),
        },
        {"role": "user", "content": query},
        {
            "role": "tool",
            "name": "research_subagent",
            "content": fact,
        },
        {
            "role": "tool",
            "name": "calculation_subagent",
            "content": f"8 + 13 = {total}",
        },
    ]
    return complete(messages)
