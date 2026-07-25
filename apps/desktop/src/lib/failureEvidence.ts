import type {
  FailureEvidenceSnapshot,
  FailureEvidenceSpan,
  SpanDetail,
  SpanRow,
} from "./types";

function compareEvidenceSpans(
  left: FailureEvidenceSpan,
  right: FailureEvidenceSpan,
): number {
  return (
    left.startTimeUnixNano - right.startTimeUnixNano ||
    left.spanId.localeCompare(right.spanId)
  );
}

export function canonicalFailureSpanId(
  spans: FailureEvidenceSpan[],
): string | null {
  const roots = spans
    .filter((span) => span.parentSpanId == null)
    .slice()
    .sort(compareEvidenceSpans);
  return roots[0]?.spanId ?? null;
}

export function failureEvidenceTiming(
  snapshot: FailureEvidenceSnapshot,
): { startNs: number; endNs: number; durationNs: number } | null {
  if (snapshot.spans.length === 0) return null;
  const startNs = Math.min(
    ...snapshot.spans.map((span) => span.startTimeUnixNano),
  );
  const endNs = Math.max(
    startNs,
    ...snapshot.spans.map((span) =>
      span.endTimeUnixNano >= span.startTimeUnixNano
        ? span.endTimeUnixNano
        : span.startTimeUnixNano,
    ),
  );
  return { startNs, endNs, durationNs: endNs - startNs };
}

function evidenceSpanToRow(
  traceId: string,
  span: FailureEvidenceSpan,
): SpanRow {
  return {
    spanId: span.spanId,
    traceId,
    parentSpanId: span.parentSpanId,
    name: span.name,
    debrixKind: span.debrixKind,
    statusCode: span.statusCode,
    statusMessage: span.statusMessage,
    startTimeUnixNano: span.startTimeUnixNano,
    endTimeUnixNano: span.endTimeUnixNano,
    serviceName: span.serviceName,
  };
}

export function failureEvidenceToSpanRows(
  snapshot: FailureEvidenceSnapshot,
): SpanRow[] {
  return snapshot.spans.map((span) =>
    evidenceSpanToRow(snapshot.trace.traceId, span),
  );
}

export function failureEvidenceToSpanDetail(
  snapshot: FailureEvidenceSnapshot,
  spanId: string,
): SpanDetail | null {
  const span = snapshot.spans.find((candidate) => candidate.spanId === spanId);
  if (!span) return null;
  return {
    span: evidenceSpanToRow(snapshot.trace.traceId, span),
    attributes: span.attributes
      .slice()
      .sort((left, right) => left.ordinal - right.ordinal)
      .map(({ ordinal, key, value }) => ({ ordinal, key, value })),
    events: span.events
      .slice()
      .sort((left, right) => left.ordinal - right.ordinal)
      .map(({ ordinal, name, timeUnixNano, attributes }) => ({
        ordinal,
        name,
        timeUnixNano,
        attributesJson:
          attributes == null ? null : JSON.stringify(attributes),
    })),
  };
}

export function failureWorkspaceLayout(width: number): {
  showRail: boolean;
  dockInspector: boolean;
} {
  return {
    showRail: width >= 700,
    dockInspector: width >= 1_100,
  };
}
