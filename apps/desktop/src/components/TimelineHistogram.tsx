import {
  useCallback,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type WheelEvent as ReactWheelEvent,
} from "react";
import {
  formatClockNs,
  formatWindowLabel,
  nowNs,
} from "../lib/time";
import type { TimelineBucket } from "../lib/types";

type Props = {
  buckets: TimelineBucket[];
  collapsed: boolean;
  onToggleCollapsed: () => void;
  /** Overview window shown by the histogram. */
  viewFromNs: number;
  viewToNs: number;
  onViewChange: (fromNs: number, toNs: number) => void;
  /** Active filter selection inside the view. Null = entire view. */
  selFromNs: number | null;
  selToNs: number | null;
  onSelectionChange: (fromNs: number | null, toNs: number | null) => void;
  liveEnabled: boolean;
  onClearSelection?: () => void;
};

type DragMode = "move" | "resize-start" | "resize-end" | "create";

type DragState = {
  mode: DragMode;
  pointerId: number;
  originX: number;
  originSelFrom: number;
  originSelTo: number;
  createAnchorNs: number;
  moved: boolean;
  prevSelFrom: number | null;
  prevSelTo: number | null;
  lastFrom: number;
  lastTo: number;
};

type HoverInfo = {
  x: number;
  bucket: TimelineBucket | null;
  atNs: number;
};

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

function axisTicks(fromNs: number, toNs: number): number[] {
  const span = Math.max(toNs - fromNs, 1);
  const spanMs = span / 1_000_000;
  const day = 24 * 60 * 60 * 1000;
  const niceMs = [
    1_000, 5_000, 15_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000,
    1_800_000, 3_600_000, 3 * 3_600_000, 6 * 3_600_000, 12 * 3_600_000, day,
    2 * day, 7 * day, 14 * day, 30 * day,
  ];
  let stepMs = niceMs[0];
  for (const candidate of niceMs) {
    if (spanMs / candidate <= 7) {
      stepMs = candidate;
      break;
    }
    stepMs = candidate;
  }
  const stepNs = stepMs * 1_000_000;
  const first = Math.ceil(fromNs / stepNs) * stepNs;
  const ticks: number[] = [];
  for (let t = first; t < toNs; t += stepNs) {
    ticks.push(t);
    if (ticks.length > 12) break;
  }
  return ticks;
}

const EDGE_HIT_PX = 10;
const DRAG_THRESHOLD_PX = 4;

export function TimelineHistogram({
  buckets,
  collapsed,
  onToggleCollapsed,
  viewFromNs,
  viewToNs,
  onViewChange,
  selFromNs,
  selToNs,
  onSelectionChange,
  liveEnabled,
  onClearSelection,
}: Props) {
  const trackRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<DragState | null>(null);
  const [dragging, setDragging] = useState(false);
  const [hover, setHover] = useState<HoverInfo | null>(null);

  const viewSpan = Math.max(viewToNs - viewFromNs, 1);
  const maxCount = useMemo(
    () => Math.max(1, ...buckets.map((b) => b.count)),
    [buckets],
  );

  const hasSelection = selFromNs != null && selToNs != null;
  const effectiveSelFrom = hasSelection ? selFromNs : viewFromNs;
  const effectiveSelTo = hasSelection ? selToNs : viewToNs;
  const selLeftPct = clamp(
    ((effectiveSelFrom - viewFromNs) / viewSpan) * 100,
    0,
    100,
  );
  const selWidthPct = clamp(
    ((effectiveSelTo - effectiveSelFrom) / viewSpan) * 100,
    0.5,
    100 - selLeftPct,
  );

  const ticks = useMemo(
    () => axisTicks(viewFromNs, viewToNs),
    [viewFromNs, viewToNs],
  );

  const nsAtClientX = useCallback(
    (clientX: number): number => {
      const el = trackRef.current;
      if (!el) return viewFromNs;
      const rect = el.getBoundingClientRect();
      const ratio = clamp((clientX - rect.left) / Math.max(rect.width, 1), 0, 1);
      return viewFromNs + ratio * viewSpan;
    },
    [viewFromNs, viewSpan],
  );

  const bucketAtNs = useCallback(
    (atNs: number): TimelineBucket | null => {
      for (const b of buckets) {
        if (atNs >= b.startNs && atNs < b.endNs) return b;
      }
      return buckets.length > 0 ? buckets[buckets.length - 1] : null;
    },
    [buckets],
  );

  const panView = (direction: -1 | 1) => {
    const delta = viewSpan * 0.25 * direction;
    onViewChange(viewFromNs + delta, viewToNs + delta);
    if (hasSelection) {
      onSelectionChange(selFromNs + delta, selToNs + delta);
    }
  };

  const zoomView = (factor: number, aroundNs: number) => {
    // Allow multi-day All windows (old hard cap at 24h caused snap/flicker).
    const maxSpan = 90 * 24 * 60 * 60 * 1_000_000_000;
    const newSpan = clamp(viewSpan * factor, 5_000_000_000, maxSpan);
    const ratio = (aroundNs - viewFromNs) / viewSpan;
    const nextFrom = aroundNs - ratio * newSpan;
    const nextTo = nextFrom + newSpan;
    onViewChange(nextFrom, nextTo);
    if (hasSelection) {
      const from = clamp(selFromNs, nextFrom, nextTo);
      const to = clamp(selToNs, nextFrom, nextTo);
      if (to - from < newSpan * 0.02) {
        onSelectionChange(null, null);
      } else {
        onSelectionChange(from, to);
      }
    }
  };

  const onWheel = (e: ReactWheelEvent) => {
    e.preventDefault();
    const around = nsAtClientX(e.clientX);
    const factor = e.deltaY > 0 ? 1.2 : 1 / 1.2;
    zoomView(factor, around);
  };

  const hitTestMode = (clientX: number): DragMode => {
    const el = trackRef.current;
    if (!el || !hasSelection) return "create";
    const rect = el.getBoundingClientRect();
    const x = clientX - rect.left;
    const leftPx = (selLeftPct / 100) * rect.width;
    const rightPx = ((selLeftPct + selWidthPct) / 100) * rect.width;
    if (Math.abs(x - leftPx) <= EDGE_HIT_PX) return "resize-start";
    if (Math.abs(x - rightPx) <= EDGE_HIT_PX) return "resize-end";
    if (x >= leftPx && x <= rightPx) return "move";
    return "create";
  };

  const onPointerDownTrack = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const mode = hitTestMode(e.clientX);
    const anchor = nsAtClientX(e.clientX);
    dragRef.current = {
      mode,
      pointerId: e.pointerId,
      originX: e.clientX,
      originSelFrom: effectiveSelFrom,
      originSelTo: effectiveSelTo,
      createAnchorNs: anchor,
      moved: false,
      prevSelFrom: selFromNs,
      prevSelTo: selToNs,
      lastFrom: mode === "create" ? anchor : effectiveSelFrom,
      lastTo: mode === "create" ? anchor : effectiveSelTo,
    };
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    setHover(null);

    // Seed a zero-width selection immediately so the frame appears while dragging.
    if (mode === "create") {
      onSelectionChange(anchor, anchor);
    }
  };

  const onPointerMoveTrack = (e: ReactPointerEvent<HTMLDivElement>) => {
    const atNs = nsAtClientX(e.clientX);
    const rect = trackRef.current?.getBoundingClientRect();
    const drag = dragRef.current;

    if (!drag) {
      setHover({
        x: rect ? e.clientX - rect.left : 0,
        bucket: bucketAtNs(atNs),
        atNs,
      });
      return;
    }

    if (Math.abs(e.clientX - drag.originX) >= DRAG_THRESHOLD_PX) {
      drag.moved = true;
    }

    if (drag.mode === "create") {
      const a = drag.createAnchorNs;
      const b = atNs;
      const from = Math.min(a, b);
      const to = Math.max(a, b);
      drag.lastFrom = from;
      drag.lastTo = to;
      onSelectionChange(from, to);
      return;
    }

    if (!rect) return;
    const dxNs = ((e.clientX - drag.originX) / Math.max(rect.width, 1)) * viewSpan;

    if (drag.mode === "move") {
      let from = drag.originSelFrom + dxNs;
      let to = drag.originSelTo + dxNs;
      const width = to - from;
      if (from < viewFromNs) {
        from = viewFromNs;
        to = from + width;
      }
      if (to > viewToNs) {
        to = viewToNs;
        from = to - width;
      }
      drag.lastFrom = from;
      drag.lastTo = to;
      onSelectionChange(from, to);
      return;
    }

    if (drag.mode === "resize-start") {
      const from = clamp(
        drag.originSelFrom + dxNs,
        viewFromNs,
        drag.originSelTo - viewSpan * 0.005,
      );
      drag.lastFrom = from;
      drag.lastTo = drag.originSelTo;
      onSelectionChange(from, drag.originSelTo);
      return;
    }

    if (drag.mode === "resize-end") {
      const to = clamp(
        drag.originSelTo + dxNs,
        drag.originSelFrom + viewSpan * 0.005,
        viewToNs,
      );
      drag.lastFrom = drag.originSelFrom;
      drag.lastTo = to;
      onSelectionChange(drag.originSelFrom, to);
    }
  };

  const endDrag = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;

    // Click without drag: cancel a brand-new create (keep prior selection).
    if (drag.mode === "create" && !drag.moved) {
      onSelectionChange(drag.prevSelFrom, drag.prevSelTo);
    } else if (
      drag.mode === "create" &&
      drag.lastTo - drag.lastFrom < viewSpan * 0.002
    ) {
      // Tiny drag — treat as empty / clear.
      onSelectionChange(null, null);
    }

    dragRef.current = null;
    setDragging(false);
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* ignore */
    }
  };

  const jumpTo = (atNs: number) => {
    const half = viewSpan * 0.05;
    const from = clamp(atNs - half, viewFromNs, viewToNs);
    const to = clamp(atNs + half, viewFromNs, viewToNs);
    onSelectionChange(from, to);
  };

  const cursorForHover = (): string => {
    if (dragging) {
      const mode = dragRef.current?.mode;
      if (mode === "resize-start" || mode === "resize-end") return "ew-resize";
      if (mode === "move") return "grabbing";
      return "crosshair";
    }
    if (!hover || !hasSelection) return "crosshair";
    const mode = hitTestMode(
      (trackRef.current?.getBoundingClientRect().left ?? 0) + hover.x,
    );
    if (mode === "resize-start" || mode === "resize-end") return "ew-resize";
    if (mode === "move") return "grab";
    return "crosshair";
  };

  const selDurationLabel = formatWindowLabel(effectiveSelTo - effectiveSelFrom);
  const viewDurationLabel = formatWindowLabel(viewSpan);
  const showNow = liveEnabled && viewToNs >= nowNs() - 2_000_000_000;
  const showSelectionUi = hasSelection || dragging;

  return (
    <div className="border-b border-border bg-surface">
      <div className="flex items-center justify-between gap-2 px-3 py-1">
        <button
          type="button"
          onClick={onToggleCollapsed}
          className="cursor-pointer text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
        >
          {collapsed ? "Timeline" : "Hide timeline"}
        </button>
        <div className="flex items-center gap-2 font-mono text-[10px] text-muted-foreground">
          <span>
            {formatClockNs(viewFromNs)} – {formatClockNs(viewToNs)}
            <span className="mx-1.5 opacity-40">·</span>
            {viewDurationLabel}
          </span>
          {showNow ? (
            <span className="rounded bg-kind-llm px-1.5 py-0.5 text-[10px] text-kind-llm-fg">
              Now
            </span>
          ) : null}
          {hasSelection && onClearSelection ? (
            <button
              type="button"
              onClick={onClearSelection}
              className="cursor-pointer rounded border border-border px-1.5 py-0.5 text-[10px] text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg"
            >
              Clear range
            </button>
          ) : null}
        </div>
      </div>

      {collapsed ? null : (
        <div className="flex items-stretch gap-0.5 px-1 pb-1">
          <button
            type="button"
            aria-label="Pan earlier"
            onClick={() => panView(-1)}
            className="flex w-6 shrink-0 items-center justify-center text-muted-foreground hover:text-fg"
          >
            ‹
          </button>

          <div className="min-w-0 flex-1">
            <div className="relative h-5">
              {showSelectionUi ? (
                <div
                  className="pointer-events-none absolute top-0.5 flex items-center justify-center gap-1.5 rounded border border-border-hover bg-overlay px-1.5 py-0.5 text-[10px] text-fg"
                  style={{
                    left: `calc(${selLeftPct}% + ${selWidthPct / 2}%)`,
                    transform: "translateX(-50%)",
                  }}
                >
                  <span className="opacity-50">⠿</span>
                  <span className="font-mono">{selDurationLabel}</span>
                </div>
              ) : (
                <p className="px-1 text-[10px] text-muted-foreground">
                  Drag on the chart to select a time range
                </p>
              )}
            </div>

            <div
              ref={trackRef}
              className="relative h-16 select-none"
              style={{ cursor: cursorForHover() }}
              onWheel={onWheel}
              onPointerDown={onPointerDownTrack}
              onPointerMove={onPointerMoveTrack}
              onPointerUp={endDrag}
              onPointerCancel={endDrag}
              onPointerLeave={() => {
                if (!dragRef.current) setHover(null);
              }}
              onDoubleClick={(e) => jumpTo(nsAtClientX(e.clientX))}
            >
              {/* Dim outside selection (only when a range exists) */}
              {showSelectionUi ? (
                <>
                  <div
                    className="pointer-events-none absolute inset-y-0 left-0 z-[1] bg-surface-deep"
                    style={{ width: `${selLeftPct}%` }}
                  />
                  <div
                    className="pointer-events-none absolute inset-y-0 right-0 z-[1] bg-surface-deep"
                    style={{
                      width: `${Math.max(0, 100 - selLeftPct - selWidthPct)}%`,
                    }}
                  />
                </>
              ) : null}

              {/* Bars — non-interactive; track owns all pointer events */}
              <div className="pointer-events-none absolute inset-0 z-0 flex items-end gap-px px-0.5">
                {buckets.length === 0 ? (
                  <div className="flex h-full w-full items-center justify-center text-[11px] text-muted-foreground">
                    No span activity in this window
                  </div>
                ) : (
                  buckets.map((b) => {
                    const height = Math.max(
                      b.count > 0 ? 6 : 2,
                      (b.count / maxCount) * 100,
                    );
                    const errRatio =
                      b.count > 0 ? Math.min(1, b.errorCount / b.count) : 0;
                    return (
                      <div
                        key={`${b.startNs}-${b.endNs}`}
                        className="relative min-w-0 flex-1 rounded-t-sm bg-chart"
                        style={{ height: `${height}%` }}
                      >
                        {errRatio > 0 ? (
                          <span
                            className="absolute inset-x-0 bottom-0 rounded-t-sm bg-danger/85"
                            style={{
                              height: `${Math.max(10, errRatio * 100)}%`,
                            }}
                          />
                        ) : null}
                      </div>
                    );
                  })
                )}
              </div>

              {/* Selection frame + edge grips (visual only) */}
              {showSelectionUi ? (
                <div
                  className="pointer-events-none absolute inset-y-0 z-10 border border-selection-ring bg-selection-fill"
                  style={{ left: `${selLeftPct}%`, width: `${selWidthPct}%` }}
                >
                  <div className="absolute -top-px right-0 left-0 h-px bg-handle" />
                  <div className="absolute -top-3 right-1 left-1 flex justify-between font-mono text-[9px] text-handle">
                    <span>{formatClockNs(effectiveSelFrom)}</span>
                    <span>{formatClockNs(effectiveSelTo)}</span>
                  </div>
                  <span className="absolute top-1/2 left-0 flex h-7 w-3 -translate-x-1/2 -translate-y-1/2 flex-col items-center justify-center gap-0.5 rounded-sm border border-border-hover bg-control">
                    <span className="h-0.5 w-0.5 rounded-full bg-handle" />
                    <span className="h-0.5 w-0.5 rounded-full bg-handle" />
                  </span>
                  <span className="absolute top-1/2 right-0 flex h-7 w-3 translate-x-1/2 -translate-y-1/2 flex-col items-center justify-center gap-0.5 rounded-sm border border-border-hover bg-control">
                    <span className="h-0.5 w-0.5 rounded-full bg-handle" />
                    <span className="h-0.5 w-0.5 rounded-full bg-handle" />
                  </span>
                </div>
              ) : null}

              {/* Hover cursor */}
              {hover && !dragging ? (
                <div
                  className="pointer-events-none absolute inset-y-0 z-20 w-px border-l border-dashed border-ring/80"
                  style={{ left: hover.x }}
                />
              ) : null}

              {hover && !dragging ? (
                <div
                  className="pointer-events-none absolute z-30 max-w-[260px] rounded border border-border-strong bg-popover px-2.5 py-2 text-[11px] text-fg shadow-lg"
                  style={{
                    left: clamp(
                      hover.x,
                      8,
                      (trackRef.current?.clientWidth ?? 300) - 180,
                    ),
                    top: 4,
                  }}
                >
                  <div className="space-y-0.5 font-mono text-[10px] text-muted-foreground">
                    <div>
                      <span className="text-fg/70">Cursor </span>
                      {formatClockNs(hover.atNs)}
                    </div>
                    {hasSelection ? (
                      <div>
                        <span className="text-fg/70">Selection </span>
                        {formatClockNs(effectiveSelFrom)} –{" "}
                        {formatClockNs(effectiveSelTo)}
                      </div>
                    ) : null}
                    {hover.bucket ? (
                      <>
                        <div>
                          <span className="text-fg/70">Bar </span>
                          {formatClockNs(hover.bucket.startNs)} –{" "}
                          {formatClockNs(hover.bucket.endNs)}
                        </div>
                        <div>
                          <span className="text-fg/70">Count </span>
                          {hover.bucket.count}
                          {hover.bucket.errorCount > 0
                            ? ` · ${hover.bucket.errorCount} err`
                            : ""}
                        </div>
                      </>
                    ) : null}
                  </div>
                  <div className="mt-1.5 border-t border-border pt-1.5 text-[10px] leading-relaxed text-muted-foreground">
                    Drag: select range · Handles: resize · Scroll: zoom
                  </div>
                </div>
              ) : null}
            </div>

            <div className="relative mt-0.5 h-4 border-t border-border">
              <span className="absolute top-0.5 left-0 font-mono text-[9px] text-muted-foreground">
                {formatClockNs(viewFromNs)}
              </span>
              {ticks.map((t) => {
                const pct = ((t - viewFromNs) / viewSpan) * 100;
                if (pct < 8 || pct > 92) return null;
                return (
                  <span
                    key={t}
                    className="absolute top-0.5 -translate-x-1/2 font-mono text-[9px] text-muted-foreground"
                    style={{ left: `${pct}%` }}
                  >
                    {formatClockNs(t)}
                  </span>
                );
              })}
              <span className="absolute top-0.5 right-0 font-mono text-[9px] text-muted-foreground">
                {showNow ? "Now" : formatClockNs(viewToNs)}
              </span>
            </div>
          </div>

          <button
            type="button"
            aria-label="Pan later"
            onClick={() => panView(1)}
            className="flex w-6 shrink-0 items-center justify-center text-muted-foreground hover:text-fg"
          >
            ›
          </button>
        </div>
      )}
    </div>
  );
}
