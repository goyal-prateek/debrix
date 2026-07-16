# debrix (Python SDK)

Open-source instrumentation SDK for Debrix.

Package name: `debrix` (PyPI-ready). Public API (`trace_agent`, `trace_tool`, OTLP export) lands in Phase 1.

The shared semantic contract (span kinds + attribute keys) is available now via `debrix.semconv` (`SpanKind`, `Attr`, `SPAN_KINDS`), mirroring [docs/Semantic_Model.md](../../docs/Semantic_Model.md).

OTLP/HTTP export to Debrix (`http://127.0.0.1:4318`) is configured with:

```python
from debrix import configure

configure()  # or configure(batch=False) for short scripts
```

See [OTLP Contract](../../docs/OTLP_Contract.md), [Python SDK Integration Strategy](../../docs/Python_SDK_Integration_Strategy.md), and Phase 1 of the [Product Roadmap](../../docs/Product_Roadmap.md).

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
uv run python -c "import debrix; print(debrix.__version__)"
uv run pytest
```
