"""Shared LLM completion helper with Debrix message recording.

Uses an OpenAI-compatible Chat Completions API when ``OPENAI_API_KEY`` is set;
otherwise returns a deterministic stub so the demo works offline.
"""

from __future__ import annotations

import os
from typing import Any

import httpx

from debrix import SpanKind, trace_span

DEFAULT_MODEL = os.environ.get("DEBRIX_DEMO_MODEL", "gpt-4o-mini")
OPENAI_BASE_URL = os.environ.get(
    "OPENAI_BASE_URL", "https://api.openai.com/v1"
).rstrip("/")


def complete(messages: list[dict[str, Any]], *, model: str | None = None) -> str:
    """Run one model call inside an ``llm`` span with opt-in payloads."""
    resolved_model = model or DEFAULT_MODEL
    with trace_span("complete", kind=SpanKind.LLM) as span:
        span.record_messages(messages)
        api_key = os.environ.get("OPENAI_API_KEY")
        if api_key:
            content, usage = _call_openai(messages, resolved_model, api_key)
        else:
            content, usage = _stub_complete(messages), {
                "input_tokens": 0,
                "output_tokens": 0,
            }
        span.record_response(
            {
                "content": content,
                "model": resolved_model if api_key else "stub",
                "usage": usage,
            }
        )
        return content


def _stub_complete(messages: list[dict[str, Any]]) -> str:
    user = next(
        (m["content"] for m in reversed(messages) if m.get("role") == "user"),
        "",
    )
    tool_bits = [
        m["content"]
        for m in messages
        if m.get("role") == "tool"
    ]
    facts = "; ".join(tool_bits) if tool_bits else "no tool results"
    return f"[stub] Answer for {user!r} using: {facts}"


def _call_openai(
    messages: list[dict[str, Any]],
    model: str,
    api_key: str,
) -> tuple[str, dict[str, int]]:
    payload = {
        "model": model,
        "messages": [
            {k: v for k, v in m.items() if k in {"role", "content", "name"}}
            for m in messages
        ],
    }
    with httpx.Client(timeout=60.0) as client:
        resp = client.post(
            f"{OPENAI_BASE_URL}/chat/completions",
            headers={
                "Authorization": f"Bearer {api_key}",
                "Content-Type": "application/json",
            },
            json=payload,
        )
        resp.raise_for_status()
        data = resp.json()

    choice = data["choices"][0]["message"]["content"]
    usage_raw = data.get("usage") or {}
    usage = {
        "input_tokens": int(usage_raw.get("prompt_tokens") or 0),
        "output_tokens": int(usage_raw.get("completion_tokens") or 0),
    }
    return str(choice), usage
