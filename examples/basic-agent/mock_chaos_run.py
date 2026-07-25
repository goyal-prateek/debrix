#!/usr/bin/env python3
"""Phase 3 Tool Mocker demo: arg-specific mock → retry / fallback in waterfall.

Setup (Debrix desktop → Tool Mocks, ⌘3):

1. New rule
2. Kind: Local tool · Name: ``lookup``
3. Match args::

       {"topic": "otlp"}

4. Mode: Timeout (or Error)
5. Save + leave Enabled

Then run this script. ``lookup(topic=\"otlp\")`` hits the mock; other topics
stay live. The agent retries once with topic ``debrix`` so you see both a
mocked ERROR span and a successful fallback in Observe.

In Cursor (Debrix MCP): ask what failed and how the agent recovered.
"""

from __future__ import annotations

from debrix import configure, force_flush, trace_agent

from basic_agent.complete import complete
from basic_agent.tools import add, lookup


@trace_agent(name="chaos_agent")
def run_chaos_agent(query: str) -> str:
    """Call lookup for otlp (often mocked), fall back on failure, then LLM."""
    fact: str
    try:
        fact = lookup("otlp")
    except Exception as exc:  # noqa: BLE001 — demo: show retry path
        print(f"[chaos] lookup(otlp) failed ({exc!r}); falling back to debrix")
        fact = lookup("debrix")

    total = add(2, 3)
    messages = [
        {
            "role": "system",
            "content": (
                "You are a concise research assistant. "
                "Note if a tool failed and a fallback was used."
            ),
        },
        {"role": "user", "content": query},
        {"role": "tool", "name": "lookup", "content": fact},
        {"role": "tool", "name": "add", "content": f"2 + 3 = {total}"},
    ]
    return complete(messages)


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    answer = run_chaos_agent("Explain OTLP ingest for Debrix")
    print(answer)
    force_flush()


if __name__ == "__main__":
    main()
