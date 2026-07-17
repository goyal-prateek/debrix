# debrix (Python SDK)

Open-source instrumentation SDK for Debrix — local-first AI Agent DevTools.

Package name: `debrix` (PyPI-ready).

## Quick start

```python
from debrix import configure, force_flush, trace_agent, trace_tool, trace_span, SpanKind

configure(batch=False)  # OTLP/HTTP → http://127.0.0.1:4318

@trace_agent
def run_agent(query: str) -> str:
    return research(query)

@trace_tool(name="search")
def research(query: str) -> str:
    with trace_span("complete", kind=SpanKind.LLM) as span:
        span.record_messages([
            {"role": "system", "content": "You are helpful."},
            {"role": "user", "content": query},
        ])
        answer = "..."
        span.record_response({
            "content": answer,
            "usage": {"input_tokens": 10, "output_tokens": 5},
        })
        return answer

run_agent("hello")
force_flush()  # flush OTLP *and* conversation payload uploads before exit
```

Decorators also work as context managers:

```python
with trace_agent("planner") as span:
    with trace_tool("lookup"):
        ...
```

## Public API

| Symbol | Purpose |
| ------ | ------- |
| `configure()` | Install OTLP/HTTP exporter to Debrix (`:4318`) |
| `force_flush()` | Flush OTLP spans + pending `/v1/payloads` uploads (call before short scripts exit) |
| `trace_agent` | Agent boundary (decorator or `with trace_agent("name")`) |
| `trace_tool` | Tool call span; decorator records `debrix.replay.input` / `output` |
| `trace_span` | Generic / LLM / custom span context manager |
| `DebrixSpan.record_messages(...)` | Opt-in message payloads |
| `DebrixSpan.record_response(...)` | Opt-in model output / tokens |
| `SpanKind`, `Attr` | Semantic convention constants |

Nested calls propagate via OpenTelemetry context. On exception, spans are marked `ERROR` with `debrix.error.summary`.

See [Semantic Model](../../docs/Semantic_Model.md), [OTLP Contract](../../docs/OTLP_Contract.md), [Python SDK Integration Strategy](../../docs/Python_SDK_Integration_Strategy.md), and Phase 1 of the [Product Roadmap](../../docs/Product_Roadmap.md).

## Requirements

- Python ≥ 3.11
- [uv](https://docs.astral.sh/uv/)

## Install (editable)

```bash
cd packages/sdk-python
uv sync --group dev
```

## Check

```bash
uv run python -c "from debrix import trace_agent, trace_tool, trace_span; print('ok')"
uv run pytest
```
