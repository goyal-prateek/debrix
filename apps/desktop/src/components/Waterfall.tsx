import { useMemo } from "react";
import { formatDurationNs, spanBarPercents } from "../lib/time";
import { buildWaterfallTree, flattenWaterfall } from "../lib/tree";
import { STATUS_ERROR, type SpanRow } from "../lib/types";

type Props = {
  spans: SpanRow[];
  selectedSpanId: string | null;
  onSelectSpan: (spanId: string) => void;
};

function kindClass(kind: string | null | undefined): string {
  switch (kind) {
    case "agent":
      return "bg-sky-500/25 text-sky-200";
    case "tool":
      return "bg-amber-500/25 text-amber-100";
    case "llm":
      return "bg-violet-500/25 text-violet-100";
    case "mcp":
      return "bg-teal-500/25 text-teal-100";
    default:
      return "bg-white/10 text-[var(--muted)]";
  }
}

export function Waterfall({ spans, selectedSpanId, onSelectSpan }: Props) {
  const rows = useMemo(() => {
    const roots = buildWaterfallTree(spans);
    return flattenWaterfall(roots);
  }, [spans]);

  const window = useMemo(() => {
    if (spans.length === 0) return { start: 0, end: 1 };
    let start = spans[0].startTimeUnixNano;
    let end = spans[0].endTimeUnixNano;
    for (const s of spans) {
      start = Math.min(start, s.startTimeUnixNano);
      end = Math.max(end, s.endTimeUnixNano);
    }
    return { start, end: Math.max(end, start + 1) };
  }, [spans]);

  if (spans.length === 0) {
    return (
      <div className="flex h-full items-center justify-center px-6 text-sm text-[var(--muted)]">
        Select a trace to inspect its waterfall.
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="grid grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] gap-2 border-b border-white/10 px-3 py-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
        <span>Span</span>
        <span>Timeline</span>
        <span className="text-right">Dur</span>
      </div>
      <ul className="min-h-0 flex-1 overflow-auto">
        {rows.map(({ span, depth }) => {
          const selected = span.spanId === selectedSpanId;
          const errored = span.statusCode === STATUS_ERROR;
          const bar = spanBarPercents(
            span.startTimeUnixNano,
            span.endTimeUnixNano,
            window.start,
            window.end,
          );
          const duration = span.endTimeUnixNano - span.startTimeUnixNano;
          const inFlight =
            span.endTimeUnixNano <= span.startTimeUnixNano ||
            span.endTimeUnixNano === 0;

          return (
            <li key={span.spanId}>
              <button
                type="button"
                onClick={() => onSelectSpan(span.spanId)}
                className={
                  selected
                    ? "grid w-full grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] items-center gap-2 bg-[var(--accent)]/15 px-3 py-1.5 text-left"
                    : "grid w-full grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] items-center gap-2 px-3 py-1.5 text-left hover:bg-white/5"
                }
              >
                <div
                  className="flex min-w-0 items-center gap-2"
                  style={{ paddingLeft: depth * 14 }}
                >
                  <span
                    className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] uppercase tracking-wide ${kindClass(span.debrixKind)}`}
                  >
                    {span.debrixKind ?? "span"}
                  </span>
                  <span
                    className={
                      errored
                        ? "truncate text-sm text-red-200"
                        : "truncate text-sm text-[var(--fg)]"
                    }
                  >
                    {span.name}
                  </span>
                  {inFlight ? (
                    <span className="shrink-0 rounded bg-amber-500/20 px-1 py-0.5 text-[9px] uppercase tracking-wide text-amber-200">
                      in flight
                    </span>
                  ) : null}
                </div>
                <div className="relative h-3 rounded bg-white/5">
                  <div
                    className={
                      errored
                        ? "absolute top-0 h-full rounded bg-red-400/80"
                        : inFlight
                          ? "absolute top-0 h-full animate-pulse rounded bg-amber-400/70"
                          : "absolute top-0 h-full rounded bg-[var(--accent)]/80"
                    }
                    style={{ left: `${bar.left}%`, width: `${bar.width}%` }}
                  />
                </div>
                <span className="text-right font-mono text-xs text-[var(--muted)]">
                  {inFlight ? "…" : formatDurationNs(duration)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
