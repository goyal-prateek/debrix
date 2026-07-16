"""Debrix span wrapper with opt-in message / response recording."""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from typing import Any

from opentelemetry.trace import Span, Status, StatusCode

from debrix.semconv import Attr

__all__ = ["DebrixSpan", "ALLOWED_MESSAGE_ROLES"]

ALLOWED_MESSAGE_ROLES: frozenset[str] = frozenset(
    {"system", "user", "assistant", "tool"}
)


class DebrixSpan:
    """Thin wrapper around an OpenTelemetry span with Debrix helpers."""

    def __init__(self, span: Span) -> None:
        self._span = span

    @property
    def otel_span(self) -> Span:
        """Underlying OpenTelemetry span."""
        return self._span

    def record_messages(
        self,
        messages: Sequence[Mapping[str, Any]],
    ) -> None:
        """Record opt-in conversation messages on this span.

        Each message must include ``role`` (system|user|assistant|tool) and
        ``content`` (string). An optional ``name`` is allowed (tool name when
        ``role`` is ``tool``). Stored as a JSON string on ``debrix.messages``.
        """
        normalized: list[dict[str, str]] = []
        for i, msg in enumerate(messages):
            if not isinstance(msg, Mapping):
                raise TypeError(
                    f"messages[{i}] must be a mapping, got {type(msg).__name__}"
                )
            role = msg.get("role")
            content = msg.get("content")
            if not isinstance(role, str) or role not in ALLOWED_MESSAGE_ROLES:
                raise ValueError(
                    f"messages[{i}].role must be one of "
                    f"{sorted(ALLOWED_MESSAGE_ROLES)}, got {role!r}"
                )
            if not isinstance(content, str):
                raise TypeError(
                    f"messages[{i}].content must be a str, "
                    f"got {type(content).__name__}"
                )
            entry: dict[str, str] = {"role": role, "content": content}
            name = msg.get("name")
            if name is not None:
                if not isinstance(name, str):
                    raise TypeError(
                        f"messages[{i}].name must be a str when provided, "
                        f"got {type(name).__name__}"
                    )
                entry["name"] = name
            normalized.append(entry)

        self._span.set_attribute(Attr.MESSAGES, json.dumps(normalized))

    def record_response(self, response: Mapping[str, Any]) -> None:
        """Record opt-in model output / usage on this span.

        Expected loose shape (extra keys allowed)::

            {
              "content": "...",
              "model": "...",
              "usage": {"input_tokens": 0, "output_tokens": 0}
            }

        Stored as a JSON string on ``debrix.response``.
        """
        if not isinstance(response, Mapping):
            raise TypeError(
                f"response must be a mapping, got {type(response).__name__}"
            )
        self._span.set_attribute(Attr.RESPONSE, json.dumps(dict(response)))

    def record_exception(self, exc: BaseException) -> None:
        """Mark the span as errored and attach a short Debrix summary."""
        self._span.set_status(Status(StatusCode.ERROR, str(exc)))
        self._span.record_exception(exc)
        summary = f"{type(exc).__name__}: {exc}"
        if len(summary) > 200:
            summary = summary[:197] + "..."
        self._span.set_attribute(Attr.ERROR_SUMMARY, summary)

    def set_attribute(self, key: str, value: Any) -> None:
        """Set an attribute on the underlying span."""
        self._span.set_attribute(key, value)
