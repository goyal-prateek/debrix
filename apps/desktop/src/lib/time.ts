import type { RelativeTimeRange, TimeRange } from "./types";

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

const RELATIVE_WINDOW_MS: Record<RelativeTimeRange, number> = {
  "5m": 5 * 60 * 1000,
  "15m": 15 * 60 * 1000,
  "30m": 30 * 60 * 1000,
  "1h": 60 * 60 * 1000,
  "6h": 6 * 60 * 60 * 1000,
  "12h": 12 * 60 * 60 * 1000,
  "1d": 24 * 60 * 60 * 1000,
  "2d": 2 * 24 * 60 * 60 * 1000,
  "7d": 7 * 24 * 60 * 60 * 1000,
  "14d": 14 * 24 * 60 * 60 * 1000,
  "30d": 30 * 24 * 60 * 60 * 1000,
};

export const RELATIVE_TIME_PRESETS: {
  id: RelativeTimeRange | "all";
  label: string;
}[] = [
  { id: "5m", label: "Last 5 minutes" },
  { id: "15m", label: "Last 15 minutes" },
  { id: "30m", label: "Last 30 minutes" },
  { id: "1h", label: "Last hour" },
  { id: "6h", label: "Last 6 hours" },
  { id: "12h", label: "Last 12 hours" },
  { id: "1d", label: "Last day" },
  { id: "2d", label: "Last 2 days" },
  { id: "7d", label: "Last 7 days" },
  { id: "14d", label: "Last 14 days" },
  { id: "30d", label: "Last 30 days" },
  { id: "all", label: "All time" },
];

export function isRelativeTimeRange(range: TimeRange): range is RelativeTimeRange {
  return range !== "all" && range !== "custom";
}

/** Sliding overview window for relative presets. `all` / `custom` have no fixed window. */
export function timeRangeToWindowMs(range: TimeRange): number | null {
  if (isRelativeTimeRange(range)) return RELATIVE_WINDOW_MS[range];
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
 * For `custom`, pass absolute bounds via `customFromNs` / `customToNs`.
 */
export function initialViewWindow(
  range: TimeRange,
  nowMs: number = Date.now(),
  customFromNs: number | null = null,
  customToNs: number | null = null,
): { from: number | null; to: number | null } {
  if (range === "all") {
    return { from: null, to: null };
  }
  if (range === "custom") {
    return { from: customFromNs, to: customToNs };
  }
  const to = nowNs(nowMs);
  const from = timeRangeToFromNs(range, nowMs);
  return { from, to };
}

/**
 * Resolve from/to for `list_traces` / SQL search.
 * Brush > custom absolute > all (unbound) > view window (relative).
 */
export function resolveTraceTimeFilter(args: {
  timeRange: TimeRange;
  viewFromNs: number | null;
  viewToNs: number | null;
  selFromNs: number | null;
  selToNs: number | null;
  customFromNs?: number | null;
  customToNs?: number | null;
}): { fromNs: number | null; toNs: number | null } {
  const {
    timeRange,
    viewFromNs,
    viewToNs,
    selFromNs,
    selToNs,
    customFromNs = null,
    customToNs = null,
  } = args;
  if (selFromNs != null && selToNs != null) {
    return { fromNs: selFromNs, toNs: selToNs };
  }
  if (timeRange === "custom") {
    return { fromNs: customFromNs, toNs: customToNs };
  }
  if (timeRange === "all") {
    return { fromNs: null, toNs: null };
  }
  return { fromNs: viewFromNs, toNs: viewToNs };
}

/** Timeline query bounds: same rules as trace filter. */
export function resolveTimelineBounds(args: {
  timeRange: TimeRange;
  viewFromNs: number | null;
  viewToNs: number | null;
  selFromNs: number | null;
  selToNs: number | null;
  customFromNs?: number | null;
  customToNs?: number | null;
}): { fromNs: number | null; toNs: number | null } {
  return resolveTraceTimeFilter(args);
}

/** Label for the time-range trigger button. */
export function formatTimeRangeLabel(
  timeRange: TimeRange,
  customFromNs: number | null = null,
  customToNs: number | null = null,
): string {
  if (timeRange === "all") return "All time";
  if (timeRange === "custom") {
    if (customFromNs != null && customToNs != null) {
      const from = new Date(customFromNs / 1_000_000);
      const to = new Date(customToNs / 1_000_000);
      const opts: Intl.DateTimeFormatOptions = {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      };
      return `${from.toLocaleString(undefined, opts)} – ${to.toLocaleString(undefined, opts)}`;
    }
    return "Custom range";
  }
  return (
    RELATIVE_TIME_PRESETS.find((p) => p.id === timeRange)?.label ??
    "Last 15 minutes"
  );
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

/** Convert ns → value for `<input type="datetime-local">` (local TZ). */
export function nsToDatetimeLocalValue(ns: number): string {
  const d = new Date(ns / 1_000_000);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

/** Parse `<input type="datetime-local">` value → ns. */
export function datetimeLocalValueToNs(value: string): number | null {
  if (!value) return null;
  const ms = new Date(value).getTime();
  if (Number.isNaN(ms)) return null;
  return ms * 1_000_000;
}
