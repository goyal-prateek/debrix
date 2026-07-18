#!/usr/bin/env python3
"""Minimal MCP Tool Mocker demo using ``debrix.mcp.MockableClient``.

No real MCP server required — a fake client stands in for a remote tool.
Enable a mock in Debrix (Tool Mocks → kind MCP, name ``query``, server
``demo-db``, mode Timeout) and re-run to see a mocked span.
"""

from __future__ import annotations

import asyncio

from debrix import configure, force_flush, trace_agent
from debrix.mcp import MockableClient
from debrix.mocks import MockToolError


class FakeDbClient:
    """Stand-in for an MCP client with ``call_tool``."""

    server_name = "demo-db"

    async def call_tool(self, name: str, arguments: dict | None = None) -> dict:
        args = arguments or {}
        print(f"[live] {name}({args})")
        return {"rows": [{"ok": True}], "sql": args.get("sql")}


@trace_agent(name="mcp_mock_agent")
async def run() -> str:
    client = MockableClient(FakeDbClient(), server="demo-db")
    try:
        result = await client.call_tool("query", {"sql": "select 1"})
        return f"ok: {result}"
    except MockToolError as exc:
        return f"mocked failure: {exc.kind}: {exc.message}"


async def main() -> None:
    configure(batch=False, service_name="mcp-mock-demo")
    print(await run())
    force_flush()


if __name__ == "__main__":
    asyncio.run(main())
