"""Keep offline scenario tests completely isolated from a running Debrix app."""

from __future__ import annotations

import pytest
from debrix.control import ControlUnmanaged
from opentelemetry import trace
from opentelemetry.sdk.trace import TracerProvider
from opentelemetry.sdk.trace.export import SimpleSpanProcessor
from opentelemetry.sdk.trace.export.in_memory_span_exporter import (
    InMemorySpanExporter,
)


def pytest_configure() -> None:
    """Capture test spans in memory instead of exporting them to Desktop."""

    if isinstance(trace.get_tracer_provider(), TracerProvider):
        return
    provider = TracerProvider()
    provider.add_span_processor(SimpleSpanProcessor(InMemorySpanExporter()))
    trace.set_tracer_provider(provider)


@pytest.fixture(autouse=True)
def isolate_debrix_runtime(monkeypatch: pytest.MonkeyPatch) -> None:
    """Prevent fake-provider tests from consulting live control/mock services."""

    monkeypatch.setattr(
        "debrix.tracing.resolve_runtime_control",
        lambda *args, **kwargs: ControlUnmanaged(),
    )
    monkeypatch.setattr(
        "debrix.tracing.resolve_mock",
        lambda *args, **kwargs: None,
    )
    monkeypatch.setattr(
        "debrix.llm.resolve_runtime_control",
        lambda *args, **kwargs: ControlUnmanaged(),
    )
    monkeypatch.setattr(
        "debrix.llm.resolve_mock",
        lambda *args, **kwargs: None,
    )
