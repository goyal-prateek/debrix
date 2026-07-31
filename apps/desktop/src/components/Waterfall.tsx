import { ChevronDown, ChevronRight } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { formatDurationNs, spanBarPercents } from "../lib/time";
import { buildWaterfallTree, flattenWaterfall } from "../lib/tree";
import { STATUS_ERROR, type SpanRow } from "../lib/types";
import { virtualRowWindow } from "../lib/virtualRows";

type Props = {
  spans: SpanRow[];
  selectedSpanId: string | null;
  onSelectSpan: (spanId: string) => void;
  /** When a trace is selected but has no spans. */
  hasSelectedTrace?: boolean;
  mode?: "live" | "recorded";
};

const WATERFALL_ROW_HEIGHT = 36;
const WATERFALL_VIRTUALIZE_AFTER = 200;
const WATERFALL_OVERSCAN = 12;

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
  const listRef = useRef<HTMLUListElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(480);
  const roots = useMemo(() => buildWaterfallTree(spans), [spans]);
  const rows = useMemo(() => {
    return flattenWaterfall(roots, collapsedSpanIds);
  }, [collapsedSpanIds, roots]);
  const virtualized = rows.length > WATERFALL_VIRTUALIZE_AFTER;
  const rowWindow = useMemo(
    () =>
      virtualized
        ? virtualRowWindow({
            total: rows.length,
            scrollTop,
            viewportHeight,
            rowHeight: WATERFALL_ROW_HEIGHT,
            overscan: WATERFALL_OVERSCAN,
          })
        : {
            start: 0,
            end: rows.length,
            topSpacer: 0,
            bottomSpacer: 0,
          },
    [rows.length, scrollTop, viewportHeight, virtualized],
  );
  const selectedRowIndex = useMemo(
    () =>
      selectedSpanId
        ? rows.findIndex(({ span }) => span.spanId === selectedSpanId)
        : -1,
    [rows, selectedSpanId],
  );
  const selectedRowIsVisible =
    selectedRowIndex >= rowWindow.start && selectedRowIndex < rowWindow.end;

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const update = () => setViewportHeight(list.clientHeight || 480);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(list);
    return () => observer.disconnect();
  }, []);

  const toggleCollapsed = (spanId: string) => {
    setCollapsedSpanIds((current) => {
      const next = new Set(current);
      if (next.has(spanId)) next.delete(spanId);
      else next.add(spanId);
      return next;
    });
  };

  const focusRow = (index: number) => {
    const target = rows[Math.max(0, Math.min(rows.length - 1, index))];
    if (!target) return;
    onSelectSpan(target.span.spanId);
    if (virtualized && listRef.current) {
      listRef.current.scrollTop = index * WATERFALL_ROW_HEIGHT;
      setScrollTop(listRef.current.scrollTop);
    }
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        document
          .getElementById(`waterfall-span-${target.span.spanId}`)
          ?.focus();
      });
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
      <ul
        aria-label={`Trace waterfall, ${rows.length} spans`}
        className="min-h-0 flex-1 overflow-auto"
        onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
        ref={listRef}
      >
        {rowWindow.topSpacer > 0 ? (
          <li
            aria-hidden
            role="presentation"
            style={{ height: rowWindow.topSpacer }}
          />
        ) : null}
        {rows
          .slice(rowWindow.start, rowWindow.end)
          .map(({ span, depth, children }, visibleIndex) => {
          const rowIndex = rowWindow.start + visibleIndex;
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
            <li
              aria-posinset={rowIndex + 1}
              aria-setsize={rows.length}
              data-waterfall-row
              key={span.spanId}
              className="relative min-h-9"
            >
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
                aria-label={`${span.name}, span ${rowIndex + 1} of ${rows.length}`}
                type="button"
                onClick={() => onSelectSpan(span.spanId)}
                onKeyDown={(event) => {
                  if (event.key === "ArrowDown") {
                    event.preventDefault();
                    focusRow(rowIndex + 1);
                  } else if (event.key === "ArrowUp") {
                    event.preventDefault();
                    focusRow(rowIndex - 1);
                  } else if (event.key === "Home") {
                    event.preventDefault();
                    focusRow(0);
                  } else if (event.key === "End") {
                    event.preventDefault();
                    focusRow(rows.length - 1);
                  }
                }}
                aria-current={selected ? "true" : undefined}
                id={`waterfall-span-${span.spanId}`}
                tabIndex={
                  selected ||
                  (!selectedRowIsVisible && rowIndex === rowWindow.start)
                    ? 0
                    : -1
                }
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
        {rowWindow.bottomSpacer > 0 ? (
          <li
            aria-hidden
            role="presentation"
            style={{ height: rowWindow.bottomSpacer }}
          />
        ) : null}
      </ul>
    </div>
  );
}
