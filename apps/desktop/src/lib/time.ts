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

export function timeRangeToWindowMs(range: TimeRange): number {
  if (range === "15m") return 15 * 60 * 1000;
  if (range === "1h") return 60 * 60 * 1000;
  return 5 * 60 * 1000; // default overview for "all"
}

export function timeRangeToFromNs(range: TimeRange): number | null {
  if (range === "all") return null;
  const nowMs = Date.now();
  return (nowMs - timeRangeToWindowMs(range)) * 1_000_000;
}

export function nowNs(): number {
  return Date.now() * 1_000_000;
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
