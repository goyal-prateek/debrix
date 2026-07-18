#!/usr/bin/env python3
"""Phase 4.1 Deterministic Replay Mode B demo (selective LLM stub).

1. Start Debrix desktop (OTLP on :17418), capture messages = full.
2. Run this script once — Observe ``mode_b_agent`` with two ``complete`` LLM spans.
3. Replay → **Tools + LLM** → pin only the **first** LLM call (uncheck the second).
4. Run again. First LLM span has ``debrix.stub=replay``; second hits the live/stub provider.

Requires ``debrix.llm.complete`` (wired via ``basic_agent.complete``).
"""

from __future__ import annotations

from debrix import configure, force_flush, trace_agent

from basic_agent.complete import complete
from basic_agent.tools import lookup


@trace_agent(name="mode_b_agent")
def run_mode_b_agent(query: str) -> str:
    fact = lookup("otlp")
    draft = complete(
        [
            {
                "role": "system",
                "content": "Draft a one-line note from the tool fact.",
            },
            {"role": "user", "content": query},
            {"role": "tool", "name": "lookup", "content": fact},
        ]
    )
    final = complete(
        [
            {
                "role": "system",
                "content": "Polish the draft into a final short answer.",
            },
            {"role": "user", "content": draft},
        ]
    )
    return final


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    answer = run_mode_b_agent("Summarize OTLP for Debrix")
    print(answer)
    force_flush()


if __name__ == "__main__":
    main()
