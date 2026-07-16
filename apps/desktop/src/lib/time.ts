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

export function timeRangeToFromNs(range: TimeRange): number | null {
  if (range === "all") return null;
  const nowMs = Date.now();
  const windowMs = range === "15m" ? 15 * 60 * 1000 : 60 * 60 * 1000;
  return (nowMs - windowMs) * 1_000_000;
}

/** Offset / width percentages for a span bar inside a trace window. */
export function spanBarPercents(
  spanStart: number,
  spanEnd: number,
  traceStart: number,
  traceEnd: number,
): { left: number; width: number } {
  const window = Math.max(traceEnd - traceStart, 1);
  const left = Math.max(0, Math.min(100, ((spanStart - traceStart) / window) * 100));
  const rawWidth = ((Math.max(spanEnd, spanStart) - spanStart) / window) * 100;
  const width = Math.max(0.8, Math.min(100 - left, rawWidth));
  return { left, width };
}
