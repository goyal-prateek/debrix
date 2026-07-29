"""Pinned OpenRouter calls recorded through ``debrix.llm.complete``."""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from typing import Any

import httpx
from debrix.llm import complete as debrix_complete

from debrix_real_demo.config import DemoSettings
from debrix_real_demo.errors import ProviderError, StructuredOutputError
from debrix_real_demo.protocols import ToolCall
from debrix_real_demo.structured import parse_json_object, require_fields

Message = Mapping[str, Any]


class OpenRouterProvider:
    """OpenAI-compatible OpenRouter adapter with no fallback provider."""

    def __init__(
        self,
        settings: DemoSettings,
        *,
        transport: httpx.BaseTransport | None = None,
    ) -> None:
        self.settings = settings
        self._transport = transport

    def request(
        self,
        messages: Sequence[Message],
        *,
        tools: Sequence[Mapping[str, Any]] | None = None,
    ) -> tuple[str, dict[str, int], str]:
        payload = {
            "model": self.settings.model,
            "messages": [dict(message) for message in messages],
            "temperature": 0,
            "max_tokens": 2_048,
        }
        if tools:
            payload["tools"] = [dict(tool) for tool in tools]
            payload["tool_choice"] = "auto"
        headers = {
            "Authorization": (f"Bearer {self.settings.openrouter_api_key}"),
            "Content-Type": "application/json",
            "HTTP-Referer": "https://github.com/goyal-prateek/debrix",
            "X-Title": "Debrix real-agent demo",
        }
        try:
            with httpx.Client(timeout=60.0, transport=self._transport) as client:
                response = client.post(
                    (f"{self.settings.openrouter_base_url}/chat/completions"),
                    headers=headers,
                    json=payload,
                )
        except httpx.HTTPError as error:
            raise ProviderError(
                f"OpenRouter request failed: {type(error).__name__}"
            ) from error
        if response.is_error:
            detail = _bounded_error_detail(response)
            detail = detail.replace(self.settings.openrouter_api_key, "[redacted]")
            suffix = f": {detail}" if detail else ""
            raise ProviderError(
                f"OpenRouter returned HTTP {response.status_code}{suffix}"
            )
        try:
            data = response.json()
            message = data["choices"][0]["message"]
        except (KeyError, IndexError, TypeError, ValueError) as error:
            raise ProviderError(
                "OpenRouter returned an invalid chat-completions response."
            ) from error
        if not isinstance(message, dict):
            raise ProviderError("OpenRouter returned an invalid assistant message.")
        content = message.get("content")
        tool_calls = message.get("tool_calls")
        if isinstance(tool_calls, list) and tool_calls:
            content = json.dumps(
                {
                    "content": content,
                    "tool_calls": tool_calls,
                },
                ensure_ascii=False,
                separators=(",", ":"),
            )
        if not isinstance(content, str):
            raise ProviderError(
                "OpenRouter returned neither text content nor a function tool call."
            )
        usage_raw = data.get("usage") or {}
        usage = {
            "input_tokens": int(usage_raw.get("prompt_tokens") or 0),
            "output_tokens": int(usage_raw.get("completion_tokens") or 0),
        }
        used_model = data.get("model")
        if not isinstance(used_model, str) or not used_model:
            used_model = self.settings.model
        return content, usage, used_model


class StructuredLLM:
    """Named, fully captured JSON completions used by all scenarios."""

    def __init__(self, provider: OpenRouterProvider) -> None:
        self.provider = provider

    def complete_json(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        required_fields: set[str],
    ) -> dict[str, Any]:
        content = debrix_complete(
            messages,
            name=name,
            call=self.provider.request,
        )
        return require_fields(parse_json_object(content), required_fields)

    def complete_tool_call(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        tools: list[dict[str, Any]],
    ) -> ToolCall:
        captured_messages = [
            {
                "role": "system",
                "content": (
                    "AVAILABLE_TOOLS_JSON="
                    + json.dumps(tools, ensure_ascii=False, separators=(",", ":"))
                ),
            },
            *messages,
        ]

        def call(
            effective_messages: Sequence[Message],
        ) -> tuple[str, dict[str, int], str]:
            return self.provider.request(effective_messages, tools=tools)

        content = debrix_complete(
            captured_messages,
            name=name,
            call=call,
        )
        response = parse_json_object(content)
        tool_calls = response.get("tool_calls")
        if not isinstance(tool_calls, list) or len(tool_calls) != 1:
            raise StructuredOutputError(
                f"{name} must return exactly one native function tool call."
            )
        raw = tool_calls[0]
        if not isinstance(raw, dict) or raw.get("type") != "function":
            raise StructuredOutputError(
                f"{name} returned an invalid function tool call."
            )
        call_id = raw.get("id")
        function = raw.get("function")
        if (
            not isinstance(call_id, str)
            or not call_id
            or not isinstance(function, dict)
            or not isinstance(function.get("name"), str)
            or not isinstance(function.get("arguments"), str)
        ):
            raise StructuredOutputError(
                f"{name} returned an incomplete function tool call."
            )
        return ToolCall(
            call_id=call_id,
            name=function["name"],
            arguments=parse_json_object(function["arguments"]),
            raw=raw,
        )


def _bounded_error_detail(response: httpx.Response) -> str:
    try:
        value = response.json()
    except ValueError:
        value = response.text.strip()
    if isinstance(value, dict) and isinstance(value.get("error"), dict):
        value = value["error"].get("message") or value["error"]
    if not isinstance(value, str):
        value = json.dumps(value, ensure_ascii=False, default=str)
    return value[:500]
