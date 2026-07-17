"""Shared LLM completion helper with Debrix message recording.

Provider order when keys are set:

1. ``OPENROUTER_API_KEY`` → OpenRouter (default model ``openrouter/free``)
2. ``GEMINI_API_KEY`` → Google Gemini OpenAI-compatible endpoint
3. otherwise → deterministic stub (offline demo)

On OpenRouter HTTP 402 (no credits for a paid model), falls back to Gemini if
configured, else the stub, so the Observe demo still completes.
"""

from __future__ import annotations

import os
import warnings
from typing import Any

import httpx

from debrix import SpanKind, trace_span

DEFAULT_OPENROUTER_MODEL = os.environ.get("DEBRIX_DEMO_MODEL", "openrouter/free")
DEFAULT_GEMINI_MODEL = os.environ.get(
    "DEBRIX_GEMINI_MODEL", "gemini-2.5-flash"
)
OPENROUTER_BASE_URL = os.environ.get(
    "OPENROUTER_BASE_URL", "https://openrouter.ai/api/v1"
).rstrip("/")
GEMINI_BASE_URL = os.environ.get(
    "GEMINI_BASE_URL",
    "https://generativelanguage.googleapis.com/v1beta/openai",
).rstrip("/")

# Back-compat alias used by README / older callers.
DEFAULT_MODEL = DEFAULT_OPENROUTER_MODEL


def complete(messages: list[dict[str, Any]], *, model: str | None = None) -> str:
    """Run one model call inside an ``llm`` span with opt-in payloads."""
    with trace_span("complete", kind=SpanKind.LLM) as span:
        span.record_messages(messages)
        content, usage, used_model = _complete_with_provider(messages, model=model)
        span.record_response(
            {
                "content": content,
                "model": used_model,
                "usage": usage,
            }
        )
        return content


def _complete_with_provider(
    messages: list[dict[str, Any]],
    *,
    model: str | None,
) -> tuple[str, dict[str, int], str]:
    openrouter_key = os.environ.get("OPENROUTER_API_KEY")
    gemini_key = os.environ.get("GEMINI_API_KEY")

    if openrouter_key:
        resolved = model or DEFAULT_OPENROUTER_MODEL
        try:
            content, usage = _call_chat_completions(
                messages,
                model=resolved,
                api_key=openrouter_key,
                base_url=OPENROUTER_BASE_URL,
                extra_headers={
                    "HTTP-Referer": "https://github.com/goyal-prateek/debrix",
                    "X-Title": "Debrix basic-agent",
                },
            )
            return content, usage, resolved
        except httpx.HTTPStatusError as exc:
            if exc.response.status_code != 402:
                raise
            detail = _api_error_detail(exc.response)
            if gemini_key:
                warnings.warn(
                    f"OpenRouter returned 402 for {resolved!r}{detail}; "
                    "falling back to Gemini.",
                    UserWarning,
                    stacklevel=3,
                )
            else:
                warnings.warn(
                    f"OpenRouter returned 402 for {resolved!r}{detail}; "
                    "falling back to stub LLM. Add credits, use "
                    "DEBRIX_DEMO_MODEL=openrouter/free, or set GEMINI_API_KEY.",
                    UserWarning,
                    stacklevel=3,
                )

    if gemini_key:
        resolved = model or DEFAULT_GEMINI_MODEL
        content, usage = _call_chat_completions(
            messages,
            model=resolved,
            api_key=gemini_key,
            base_url=GEMINI_BASE_URL,
        )
        return content, usage, resolved

    return (
        _stub_complete(messages),
        {"input_tokens": 0, "output_tokens": 0},
        "stub",
    )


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


def _api_error_detail(response: httpx.Response) -> str:
    try:
        data = response.json()
    except ValueError:
        text = response.text.strip()
        return f": {text}" if text else ""
    err = data.get("error") if isinstance(data, dict) else None
    if isinstance(err, dict):
        message = err.get("message") or err.get("metadata") or err
        return f": {message}"
    if isinstance(err, str) and err:
        return f": {err}"
    return ""


def _call_chat_completions(
    messages: list[dict[str, Any]],
    *,
    model: str,
    api_key: str,
    base_url: str,
    extra_headers: dict[str, str] | None = None,
) -> tuple[str, dict[str, int]]:
    payload = {
        "model": model,
        "messages": [
            {k: v for k, v in m.items() if k in {"role", "content", "name"}}
            for m in messages
        ],
    }
    headers = {
        "Authorization": f"Bearer {api_key}",
        "Content-Type": "application/json",
    }
    if extra_headers:
        headers.update(extra_headers)

    with httpx.Client(timeout=60.0) as client:
        resp = client.post(
            f"{base_url}/chat/completions",
            headers=headers,
            json=payload,
        )
        if resp.is_error:
            detail = _api_error_detail(resp)
            try:
                resp.raise_for_status()
            except httpx.HTTPStatusError as exc:
                if detail:
                    raise httpx.HTTPStatusError(
                        f"{exc}{detail}",
                        request=exc.request,
                        response=exc.response,
                    ) from None
                raise
        data = resp.json()

    choice = data["choices"][0]["message"]["content"]
    usage_raw = data.get("usage") or {}
    usage = {
        "input_tokens": int(usage_raw.get("prompt_tokens") or 0),
        "output_tokens": int(usage_raw.get("completion_tokens") or 0),
    }
    return str(choice), usage
