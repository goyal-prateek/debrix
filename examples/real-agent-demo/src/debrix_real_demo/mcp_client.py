"""Minimal typed wrapper around the official MCP Streamable HTTP client."""

from __future__ import annotations

import json
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from typing import Any

from mcp import ClientSession
from mcp.client.streamable_http import streamable_http_client

from debrix_real_demo.errors import RehearsalError


class McpSessionTools:
    """Expose Debrix MCP calls as decoded JSON objects."""

    def __init__(self, session: ClientSession) -> None:
        self._session = session

    async def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        result = await self._session.call_tool(name, arguments)
        if result.isError:
            raise RehearsalError(
                f"Debrix MCP tool {name} returned an error: "
                f"{_bounded_text(result.content)}"
            )
        if isinstance(result.structuredContent, dict):
            return dict(result.structuredContent)
        text = _bounded_text(result.content)
        try:
            decoded = json.loads(text)
        except json.JSONDecodeError as error:
            raise RehearsalError(
                f"Debrix MCP tool {name} returned non-JSON content."
            ) from error
        if not isinstance(decoded, dict):
            raise RehearsalError(
                f"Debrix MCP tool {name} returned a non-object result."
            )
        return decoded


@asynccontextmanager
async def connect_mcp(url: str) -> AsyncIterator[McpSessionTools]:
    """Open and initialize one official MCP Streamable HTTP session."""

    async with (
        streamable_http_client(url) as (read, write, _session_id),
        ClientSession(read, write) as session,
    ):
        await session.initialize()
        yield McpSessionTools(session)


def _bounded_text(content: list[Any]) -> str:
    chunks = [
        item.text
        for item in content
        if getattr(item, "type", None) == "text"
        and isinstance(getattr(item, "text", None), str)
    ]
    return "\n".join(chunks)[:2_000]
