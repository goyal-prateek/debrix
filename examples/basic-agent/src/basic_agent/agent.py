"""Happy-path research agent for the Debrix Observe demo."""

from __future__ import annotations

from debrix import trace_agent

from basic_agent.complete import complete
from basic_agent.tools import add, lookup


@trace_agent(name="research_agent")
def run_agent(query: str) -> str:
    """Run a small tool → LLM loop and return the model answer."""
    topic = _pick_topic(query)
    fact = lookup(topic)
    total = add(2, 3)

    messages = [
        {
            "role": "system",
            "content": (
                "You are a concise research assistant. "
                "Use the tool results provided by the host."
            ),
        },
        {"role": "user", "content": query},
        {
            "role": "tool",
            "name": "lookup",
            "content": fact,
        },
        {
            "role": "tool",
            "name": "add",
            "content": f"2 + 3 = {total}",
        },
    ]
    return complete(messages)


def _pick_topic(query: str) -> str:
    lowered = query.lower()
    for key in ("waterfall", "otlp", "debrix"):
        if key in lowered:
            return key
    return "debrix"
