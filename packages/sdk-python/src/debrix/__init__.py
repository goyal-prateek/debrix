"""Debrix — open-source instrumentation SDK for AI agents."""

from debrix.config import configure
from debrix.semconv import SPAN_KINDS, Attr, SpanKind

__version__ = "0.1.0a1"

__all__ = ["__version__", "SpanKind", "Attr", "SPAN_KINDS", "configure"]
