import { ChevronDown, ChevronRight } from "lucide-react";
import { useMemo, useState } from "react";
import { formatDurationNs, spanBarPercents } from "../lib/time";
import { buildWaterfallTree, flattenWaterfall } from "../lib/tree";
import { STATUS_ERROR, type SpanRow } from "../lib/types";

type Props = {
  spans: SpanRow[];
  selectedSpanId: string | null;
  onSelectSpan: (spanId: string) => void;
  /** When a trace is selected but has no spans. */
  hasSelectedTrace?: boolean;
  mode?: "live" | "recorded";
};

function kindClass(kind: string | null | undefined): string {
  switch (kind) {
    case "agent":
      return "bg-kind-agent text-kind-agent-fg";
    case "tool":
      return "bg-kind-tool text-kind-tool-fg";
    case "llm":
      return "bg-kind-llm text-kind-llm-fg";
    case "mcp":
      return "bg-kind-mcp text-kind-mcp-fg";
    default:
      return "bg-surface-active text-muted-foreground";
  }
}

export function Waterfall({
  spans,
  selectedSpanId,
  onSelectSpan,
  hasSelectedTrace = false,
  mode = "live",
}: Props) {
  const [collapsedSpanIds, setCollapsedSpanIds] = useState<Set<string>>(
    () => new Set(),
  );
  const roots = useMemo(() => buildWaterfallTree(spans), [spans]);
  const rows = useMemo(() => {
    return flattenWaterfall(roots, collapsedSpanIds);
  }, [collapsedSpanIds, roots]);

  const toggleCollapsed = (spanId: string) => {
    setCollapsedSpanIds((current) => {
      const next = new Set(current);
      if (next.has(spanId)) next.delete(spanId);
      else next.add(spanId);
      return next;
    });
  };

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
      <div className="flex h-full items-center justify-center px-6 text-center text-sm text-muted-foreground">
        {hasSelectedTrace
          ? "This trace has no spans."
          : "Select a trace to inspect its waterfall."}
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="grid grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] gap-2 border-b border-border px-3 py-2 text-[10px] uppercase tracking-wider text-muted-foreground">
        <span className="flex items-center gap-2">
          Span
          {mode === "recorded" ? (
            <span className="rounded border border-border-strong bg-surface px-1.5 py-0.5 text-[9px] normal-case tracking-normal text-muted-foreground">
              Recorded
            </span>
          ) : null}
        </span>
        <span>Timeline</span>
        <span className="text-right">Dur</span>
      </div>
      <ul className="min-h-0 flex-1 overflow-auto">
        {rows.map(({ span, depth, children }) => {
          const selected = span.spanId === selectedSpanId;
          const errored = span.statusCode === STATUS_ERROR;
          const canCollapse =
            span.debrixKind === "agent" && children.length > 0;
          const collapsed = canCollapse && collapsedSpanIds.has(span.spanId);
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
            <li key={span.spanId} className="relative">
              {canCollapse ? (
                <button
                  type="button"
                  onClick={() => toggleCollapsed(span.spanId)}
                  aria-expanded={!collapsed}
                  aria-label={`${collapsed ? "Expand" : "Collapse"} ${span.name}`}
                  className="absolute top-1/2 z-10 flex size-5 -translate-y-1/2 items-center justify-center rounded text-muted-foreground transition-colors hover:bg-surface-active hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring"
                  style={{ left: 10 + depth * 14 }}
                >
                  {collapsed ? (
                    <ChevronRight size={13} strokeWidth={1.75} aria-hidden />
                  ) : (
                    <ChevronDown size={13} strokeWidth={1.75} aria-hidden />
                  )}
                </button>
              ) : null}
              <button
                type="button"
                onClick={() => onSelectSpan(span.spanId)}
                aria-current={selected ? "true" : undefined}
                className={
                  selected
                    ? "grid w-full grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] items-center gap-2 border-l-2 border-ring bg-accent/15 px-3 py-1.5 text-left transition-colors duration-150"
                    : "grid w-full grid-cols-[minmax(220px,1fr)_minmax(160px,1.2fr)_72px] items-center gap-2 border-l-2 border-transparent px-3 py-1.5 text-left transition-colors duration-150 hover:bg-surface-hover"
                }
              >
                <div
                  className="flex min-w-0 items-center gap-2"
                  style={{ paddingLeft: depth * 14 + (canCollapse ? 20 : 0) }}
                >
                  <span
                    className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] uppercase tracking-wide ${kindClass(span.debrixKind)}`}
                  >
                    {span.debrixKind ?? "span"}
                  </span>
                  <span
                    className={
                      errored
                        ? "truncate text-sm text-danger-fg"
                        : "truncate text-sm text-fg"
                    }
                  >
                    {span.name}
                  </span>
                  {inFlight ? (
                    <span className="shrink-0 rounded bg-warning/20 px-1 py-0.5 text-[9px] uppercase tracking-wide text-warning-fg">
                      {mode === "recorded"
                        ? "Incomplete at capture"
                        : "in flight"}
                    </span>
                  ) : null}
                  {span.stub === "mock" ? (
                    <span className="shrink-0 rounded bg-accent/20 px-1 py-0.5 text-[9px] uppercase tracking-wide text-accent-foreground">
                      mocked
                    </span>
                  ) : null}
                  {span.stub === "replay" ? (
                    <span className="shrink-0 rounded bg-kind-tool/30 px-1 py-0.5 text-[9px] uppercase tracking-wide text-kind-tool-fg">
                      replayed
                    </span>
                  ) : null}
                </div>
                <div className="relative h-3 rounded bg-surface-hover">
                  <div
                    className={
                      errored
                        ? "absolute top-0 h-full rounded bg-danger/80"
                        : inFlight
                          ? mode === "recorded"
                            ? "absolute top-0 h-full rounded bg-warning/70"
                            : "absolute top-0 h-full animate-pulse rounded bg-warning/70"
                          : "absolute top-0 h-full rounded bg-accent/80"
                    }
                    style={{ left: `${bar.left}%`, width: `${bar.width}%` }}
                  />
                </div>
                <span className="text-right font-mono text-xs text-muted-foreground">
                  {inFlight
                    ? mode === "recorded"
                      ? "—"
                      : "…"
                    : formatDurationNs(duration)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
