"""Small strict JSON helpers for model contracts."""

from __future__ import annotations

import json
from collections.abc import Iterable, Mapping
from typing import Any

from debrix_real_demo.errors import StructuredOutputError


def parse_json_object(content: str) -> dict[str, Any]:
    """Parse one JSON object, optionally wrapped in a JSON code fence."""

    candidate = content.strip()
    if candidate.startswith("```") and candidate.endswith("```"):
        lines = candidate.splitlines()
        if len(lines) < 3 or lines[0].strip().lower() not in {
            "```",
            "```json",
        }:
            raise StructuredOutputError(
                "The model returned an unsupported fenced response."
            )
        candidate = "\n".join(lines[1:-1]).strip()
    try:
        parsed = json.loads(candidate)
    except json.JSONDecodeError as error:
        raise StructuredOutputError(
            "The model did not return the required JSON object."
        ) from error
    if not isinstance(parsed, dict):
        raise StructuredOutputError("The model response must be one JSON object.")
    return parsed


def require_fields(value: Mapping[str, Any], fields: Iterable[str]) -> dict[str, Any]:
    """Return a copy after verifying all required top-level fields exist."""

    missing = sorted(field for field in fields if field not in value)
    if missing:
        raise StructuredOutputError(
            "The model response is missing required field(s): " + ", ".join(missing)
        )
    return dict(value)
