import type { TraceFilters } from "./types";

export type TraceFocusState = {
  traceId: string;
  whereClause: string;
  liveEnabled: false;
  since: string;
  until: string;
  viewFromNs: number;
  viewToNs: number;
  filters: TraceFilters;
};

export type TraceTimeWindow = {
  since: string;
  until: string;
};

const TRACE_WINDOW_MS = 60 * 60 * 1000;

export function parseTraceTimeWindow(
  since: string | null | undefined,
  until: string | null | undefined,
): TraceTimeWindow | null {
  if (!since || !until) return null;
  const sinceMs = Date.parse(since);
  const untilMs = Date.parse(until);
  if (!Number.isFinite(sinceMs) || !Number.isFinite(untilMs)) return null;
  if (untilMs <= sinceMs) return null;
  return {
    since: new Date(sinceMs).toISOString(),
    until: new Date(untilMs).toISOString(),
  };
}

/** One hour centered on the trace start: 30 minutes before and after. */
export function traceWindowAroundNs(traceStartNs: number): TraceTimeWindow {
  const traceStartMs = traceStartNs / 1_000_000;
  const halfWindowMs = TRACE_WINDOW_MS / 2;
  return {
    since: new Date(traceStartMs - halfWindowMs).toISOString(),
    until: new Date(traceStartMs + halfWindowMs).toISOString(),
  };
}

/** Build the stable Traces state used when a trace is opened from a URL. */
export function traceFocusState(
  rawTraceId: string,
  currentFilters: TraceFilters,
  requestedWindow: TraceTimeWindow,
): TraceFocusState {
  const traceId = rawTraceId.trim().toLowerCase();
  const sqlLiteral = traceId.replace(/'/g, "''");
  const window = parseTraceTimeWindow(
    requestedWindow.since,
    requestedWindow.until,
  );
  if (!window) throw new Error("invalid trace time window");
  const viewFromNs = Date.parse(window.since) * 1_000_000;
  const viewToNs = Date.parse(window.until) * 1_000_000;

  return {
    traceId,
    whereClause: `trace_id = '${sqlLiteral}'`,
    liveEnabled: false,
    ...window,
    viewFromNs,
    viewToNs,
    filters: {
      ...currentFilters,
      agentName: "",
      timeRange: "custom",
      failedOnly: false,
      customFromNs: viewFromNs,
      customToNs: viewToNs,
    },
  };
}
