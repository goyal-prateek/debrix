#!/usr/bin/env python3
"""Phase 4 Deterministic Replay (Mode A) demo.

1. Start Debrix desktop (OTLP on :17418).
2. Run this script once — Observe the ``replay_agent`` trace with tool spans.
3. In Debrix Observe: select that trace → **Replay** (session armed).
4. Run this script again. Tool outputs come from the tape (``debrix.stub=replay``);
   the LLM stays live. The waterfall shows a **replayed** badge on tools.

Without Replay, the second run's ``unstable_lookup("otlp")`` returns a different
fact (in-process flaky counter). With Replay, both runs feed the recorded
outputs so tool-side behavior is reproducible.

Mode A does **not** stub the LLM — only tool/MCP I/O.
"""

from __future__ import annotations

from debrix import configure, force_flush, trace_agent

from basic_agent.complete import complete
from basic_agent.flaky_tools import unstable_lookup


@trace_agent(name="replay_agent")
def run_replay_agent(query: str) -> str:
    fact = unstable_lookup("otlp")
    messages = [
        {
            "role": "system",
            "content": (
                "You are a concise research assistant. "
                "Repeat the tool fact verbatim in one short sentence."
            ),
        },
        {"role": "user", "content": query},
        {"role": "tool", "name": "unstable_lookup", "content": fact},
    ]
    return complete(messages)


def main() -> None:
    configure(batch=False, service_name="basic-agent")
    answer = run_replay_agent("What does the OTLP tool fact say?")
    print(answer)
    force_flush()


if __name__ == "__main__":
    main()
