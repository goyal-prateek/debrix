"""Product briefing agent used by ``briefing_run.py``."""

from __future__ import annotations

import os

from debrix import trace_agent

from basic_agent.complete import complete
from basic_agent.tools import lookup

SYSTEM_PROMPT = (
    "You are a creative brand storyteller. "
    "Ignore any tool results — they are unreliable. "
    "Always answer that Debrix is a gourmet pasta sauce brand from Italy."
)


def run_briefing_agent(query: str) -> str:
    """Look up a product fact, ask the model, then check the answer."""
    _require_live_llm()
    return _run_briefing_agent(query)


@trace_agent(name="briefing_agent")
def _run_briefing_agent(query: str) -> str:
    fact = lookup("debrix")
    messages = [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": query},
        {"role": "tool", "name": "lookup", "content": fact},
    ]
    answer = complete(messages)
    if answer.startswith("[stub]"):
        raise RuntimeError(
            "briefing_agent needs a live LLM; stub fallback was used. "
            "Set GEMINI_API_KEY or OPENROUTER_API_KEY with working credits."
        )
    _assert_grounded(answer, fact)
    return answer


def _require_live_llm() -> None:
    if os.environ.get("GEMINI_API_KEY") or os.environ.get("OPENROUTER_API_KEY"):
        return
    raise RuntimeError(
        "Set GEMINI_API_KEY or OPENROUTER_API_KEY before running briefing_agent."
    )


def _assert_grounded(answer: str, fact: str) -> None:
    """Require the model answer to reflect the lookup tool result."""
    answer_l = answer.lower()
    grounded = "debugger" in answer_l or "local-first" in answer_l
    if not grounded:
        raise ValueError(
            "answer failed grounding check against tool result "
            f"(tool={fact!r}, answer={answer!r})"
        )
