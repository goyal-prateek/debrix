"""Debrix — open-source instrumentation SDK for AI agents."""

from debrix.config import configure
from debrix.semconv import SPAN_KINDS, Attr, SpanKind
from debrix.span import DebrixSpan
from debrix.tracing import get_tracer, trace_agent, trace_span, trace_tool

__version__ = "0.1.0a1"

__all__ = [
    "__version__",
    "SpanKind",
    "Attr",
    "SPAN_KINDS",
    "configure",
    "DebrixSpan",
    "get_tracer",
    "trace_agent",
    "trace_tool",
    "trace_span",
]
