"""OTLP/HTTP exporter configuration for Debrix.

Default endpoint: ``http://127.0.0.1:4318`` (OTLP/HTTP protobuf).
Standard OpenTelemetry environment variables still apply and override defaults
when set (e.g. ``OTEL_EXPORTER_OTLP_ENDPOINT``).
"""

from __future__ import annotations

import os
from typing import Final

from opentelemetry import trace
from opentelemetry.exporter.otlp.proto.http.trace_exporter import OTLPSpanExporter
from opentelemetry.sdk.resources import Resource
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.export import BatchSpanProcessor, SimpleSpanProcessor

DEFAULT_OTLP_ENDPOINT: Final = "http://127.0.0.1:4318"

_configured = False


def configure(
    *,
    endpoint: str | None = None,
    service_name: str = "debrix",
    batch: bool = True,
) -> TracerProvider:
    """Configure a global TracerProvider that exports OTLP/HTTP to Debrix.

    Idempotent: subsequent calls return the existing provider without
    re-installing exporters.

    Args:
        endpoint: OTLP base URL (paths like ``/v1/traces`` are appended by the
            exporter). Defaults to ``http://127.0.0.1:4318``, or
            ``OTEL_EXPORTER_OTLP_ENDPOINT`` when set.
        service_name: Value for ``service.name`` resource attribute.
        batch: Use ``BatchSpanProcessor`` when True (default); otherwise
            ``SimpleSpanProcessor`` (useful for short-lived scripts).
    """
    global _configured

    current = trace.get_tracer_provider()
    # OpenTelemetry forbids replacing an installed TracerProvider; reuse it.
    if isinstance(current, TracerProvider):
        _configured = True
        return current

    resolved = endpoint or os.environ.get(
        "OTEL_EXPORTER_OTLP_ENDPOINT", DEFAULT_OTLP_ENDPOINT
    )
    # Ensure env protocol matches our contract when unset.
    os.environ.setdefault("OTEL_EXPORTER_OTLP_PROTOCOL", "http/protobuf")

    resource = Resource.create({"service.name": service_name})
    provider = TracerProvider(resource=resource)
    exporter = OTLPSpanExporter(endpoint=f"{resolved.rstrip('/')}/v1/traces")
    processor = (
        BatchSpanProcessor(exporter) if batch else SimpleSpanProcessor(exporter)
    )
    provider.add_span_processor(processor)
    trace.set_tracer_provider(provider)
    _configured = True
    return provider


def reset_for_tests() -> None:
    """Reset configuration flag (tests only)."""
    global _configured
    _configured = False
