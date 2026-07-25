# mcp-mock-demo

Phase 3 example: wrap a duck-typed MCP client with `debrix.mcp.MockableClient`.

## Run

From this directory (with Debrix desktop running and `debrix-sdk` on `PYTHONPATH`
or installed editable):

```bash
cd examples/mcp-mock-demo
PYTHONPATH=../../../debrix-sdk/src:../basic-agent/src \
  python run.py
```

Or from `examples/basic-agent` after `uv sync`:

```bash
uv run python ../mcp-mock-demo/run.py
```

## Mock in Debrix

1. Open **Tool Mocks** (⌘3)
2. New rule · Kind **MCP** · Name `query` · Server `demo-db`
3. Mode **Timeout** · Save · Enabled
4. Re-run — waterfall shows an `mcp` span with a **mocked** badge
