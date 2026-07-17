#!/usr/bin/env python3
"""Send one OTLP/HTTP span to a running Debrix desktop app (:17418).

Usage (with Debrix app running):

    cd packages/sdk-python && uv sync
    uv run --project ../../packages/sdk-python python ../../examples/otlp-hello/send_span.py

Or from repo root after syncing the SDK:

    packages/sdk-python/.venv/bin/python examples/otlp-hello/send_span.py
"""

from __future__ import annotations

import sys
from pathlib import Path

# Allow running without install when src layout is on PYTHONPATH.
_SDK_SRC = Path(__file__).resolve().parents[2] / "packages" / "sdk-python" / "src"
if _SDK_SRC.is_dir():
    sys.path.insert(0, str(_SDK_SRC))

from opentelemetry import trace

from debrix import Attr, SpanKind, configure


def main() -> None:
    # SimpleSpanProcessor so the script exits after the export completes.
    provider = configure(batch=False, service_name="otlp-hello")
    tracer = trace.get_tracer("otlp-hello")

    with tracer.start_as_current_span("hello-debrix") as span:
        span.set_attribute(Attr.SPAN_KIND, SpanKind.CUSTOM)
        span.set_attribute("debrix.hello", True)
        print("exported span: hello-debrix")

    provider.force_flush(timeout_millis=5_000)
    print("done — check Debrix console for: [debrix/otlp] received 1 span(s)")


if __name__ == "__main__":
    main()
