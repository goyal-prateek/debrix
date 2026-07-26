"""Narrow interfaces shared by live and deterministic test models."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Protocol


@dataclass(frozen=True)
class ToolCall:
    """One validated OpenAI-compatible function tool call."""

    call_id: str
    name: str
    arguments: dict[str, Any]
    raw: dict[str, Any]

    def assistant_message(self) -> dict[str, Any]:
        return {
            "role": "assistant",
            "content": None,
            "tool_calls": [self.raw],
        }


class JsonLLM(Protocol):
    def complete_json(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        required_fields: set[str],
    ) -> dict[str, Any]: ...

    def complete_tool_call(
        self,
        *,
        name: str,
        messages: list[dict[str, Any]],
        tools: list[dict[str, Any]],
    ) -> ToolCall: ...
