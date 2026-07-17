import type { TimeRange } from "./types";

export function formatDurationNs(ns: number | null | undefined): string {
  if (ns == null || Number.isNaN(ns) || ns < 0) return "—";
  const ms = ns / 1_000_000;
  if (ms < 1) return `${(ns / 1_000).toFixed(0)}µs`;
  if (ms < 1000) return `${ms.toFixed(ms < 10 ? 1 : 0)}ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(s < 10 ? 2 : 1)}s`;
  const m = Math.floor(s / 60);
  const rem = s - m * 60;
  return `${m}m ${rem.toFixed(0)}s`;
}

export function formatRelativeTime(ns: number | null | undefined): string {
  if (ns == null) return "—";
  const ms = ns / 1_000_000;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

/** Time for Memory conversation rows — includes date when not today. */
export function formatConversationWhen(ns: number | null | undefined): string {
  if (ns == null) return "—";
  const d = new Date(ns / 1_000_000);
  if (Number.isNaN(d.getTime())) return "—";
  const now = new Date();
  const sameDay = d.toDateString() === now.toDateString();
  if (sameDay) {
    return d.toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  }
  return d.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Compact clock label for timeline axis (HH:MM:SS). */
export function formatClockNs(ns: number | null | undefined): string {
  if (ns == null) return "—";
  const d = new Date(ns / 1_000_000);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

/** Short human duration for selection pill ("1m 48s", "5m", "12s"). */
export function formatWindowLabel(ns: number): string {
  if (ns <= 0 || Number.isNaN(ns)) return "—";
  const totalSec = Math.round(ns / 1_000_000_000);
  if (totalSec < 60) return `${totalSec}s`;
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  if (m < 60) return s === 0 ? `${m}m` : `${m}m ${s}s`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  return rm === 0 ? `${h}h` : `${h}h ${rm}m`;
}

/** Sliding overview window for 15m / 1h. `all` has no fixed window. */
export function timeRangeToWindowMs(range: TimeRange): number | null {
  if (range === "15m") return 15 * 60 * 1000;
  if (range === "1h") return 60 * 60 * 1000;
  return null;
}

export function timeRangeToFromNs(
  range: TimeRange,
  nowMs: number = Date.now(),
): number | null {
  const windowMs = timeRangeToWindowMs(range);
  if (windowMs == null) return null;
  return (nowMs - windowMs) * 1_000_000;
}

export function nowNs(nowMs: number = Date.now()): number {
  return nowMs * 1_000_000;
}

/**
 * Initial histogram overview window for a preset.
 * For `all`, returns null bounds — callers must not invent a short window.
 */
export function initialViewWindow(
  range: TimeRange,
  nowMs: number = Date.now(),
): { from: number | null; to: number | null } {
  if (range === "all") {
    return { from: null, to: null };
  }
  const to = nowNs(nowMs);
  const from = timeRangeToFromNs(range, nowMs);
  return { from, to };
}

/**
 * Resolve from/to for `list_traces` / SQL search.
 * Brush selection wins; `all` with no brush is unbounded (null/null).
 */
export function resolveTraceTimeFilter(args: {
  timeRange: TimeRange;
  viewFromNs: number | null;
  viewToNs: number | null;
  selFromNs: number | null;
  selToNs: number | null;
}): { fromNs: number | null; toNs: number | null } {
  const { timeRange, viewFromNs, viewToNs, selFromNs, selToNs } = args;
  if (selFromNs != null && selToNs != null) {
    return { fromNs: selFromNs, toNs: selToNs };
  }
  if (timeRange === "all") {
    return { fromNs: null, toNs: null };
  }
  return { fromNs: viewFromNs, toNs: viewToNs };
}

/** Timeline query bounds: same rules as trace filter (brush > all > view). */
export function resolveTimelineBounds(args: {
  timeRange: TimeRange;
  viewFromNs: number | null;
  viewToNs: number | null;
  selFromNs: number | null;
  selToNs: number | null;
}): { fromNs: number | null; toNs: number | null } {
  return resolveTraceTimeFilter(args);
}

/** Offset / width percentages for a span bar inside a trace window. */
export function spanBarPercents(
  spanStart: number,
  spanEnd: number,
  traceStart: number,
  traceEnd: number,
): { left: number; width: number } {
  const window = Math.max(traceEnd - traceStart, 1);
  const left = Math.max(
    0,
    Math.min(100, ((spanStart - traceStart) / window) * 100),
  );
  const rawWidth = ((Math.max(spanEnd, spanStart) - spanStart) / window) * 100;
  const width = Math.max(0.8, Math.min(100 - left, rawWidth));
  return { left, width };
}
