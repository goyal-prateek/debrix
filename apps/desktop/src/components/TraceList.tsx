import { formatDurationNs, formatRelativeTime, spanBarPercents } from "../lib/time";
import type { TraceRow } from "../lib/types";

type Props = {
  traces: TraceRow[];
  selectedTraceId: string | null;
  onSelect: (traceId: string) => void;
  /** True when the DB has no spans at all. */
  virgin?: boolean;
  /** True when agent / failed / SQL filters are narrowing the list. */
  hasActiveFilters?: boolean;
  otlpPort?: number | null;
  onOpenIde?: () => void;
  onClearFilters?: () => void;
  /** When true, list is refreshing. */
  busy?: boolean;
};

export function TraceList({
  traces,
  selectedTraceId,
  onSelect,
  virgin = false,
  hasActiveFilters = false,
  otlpPort,
  onOpenIde,
  onClearFilters,
  busy = false,
}: Props) {
  if (traces.length === 0) {
    if (virgin) {
      return (
        <div className="flex h-full flex-col items-center justify-center gap-2 px-3 py-8 text-center">
          <p className="text-sm text-muted-foreground">No traces yet.</p>
          <p className="max-w-[220px] text-xs text-muted-foreground">
            Run an instrumented agent, or send OTLP to :
            {otlpPort ?? "—"}.
          </p>
          {onOpenIde ? (
            <button
              type="button"
              onClick={onOpenIde}
              className="mt-1 cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-sm text-fg transition-colors duration-150 hover:border-ring"
            >
              Open IDE setup
            </button>
          ) : null}
        </div>
      );
    }
    if (hasActiveFilters) {
      return (
        <div className="flex h-full flex-col items-center justify-center gap-2 px-3 py-8 text-center">
          <p className="text-sm text-muted-foreground">No traces match filters.</p>
          {onClearFilters ? (
            <button
              type="button"
              onClick={onClearFilters}
              className="mt-1 cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-sm text-fg transition-colors duration-150 hover:border-ring"
            >
              Clear filters
            </button>
          ) : null}
        </div>
      );
    }
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 py-8 text-center">
        <p className="text-sm text-muted-foreground">No traces in this time window.</p>
        <p className="max-w-[220px] text-xs text-muted-foreground">
          Try a wider range, or wait for new runs.
        </p>
      </div>
    );
  }

  const maxDur = Math.max(
    1,
    ...traces.map((t) => t.durationNs ?? 0).filter((n) => n > 0),
  );

  return (
    <ul
      className="h-full min-h-0 overflow-y-auto overflow-x-hidden"
      aria-busy={busy || undefined}
    >
      {traces.map((t) => {
        const selected = t.traceId === selectedTraceId;
        const dur = t.durationNs ?? 0;
        const bar = spanBarPercents(0, dur, 0, maxDur);
        const label = t.agentName ?? t.serviceName ?? "trace";
        const shortId =
          t.traceId.length > 12 ? `${t.traceId.slice(0, 8)}…` : t.traceId;
        return (
          <li key={t.traceId}>
            <button
              type="button"
              onClick={() => onSelect(t.traceId)}
              aria-current={selected ? "true" : undefined}
              className={
                selected
                  ? "w-full cursor-pointer border-l-2 border-ring bg-surface-active px-3 py-2 text-left transition-colors duration-150"
                  : "w-full cursor-pointer border-l-2 border-transparent px-3 py-2 text-left transition-colors duration-150 hover:bg-surface-hover"
              }
            >
              <div className="flex items-center justify-between gap-2">
                <span className="truncate text-sm font-medium text-fg">
                  {label}
                </span>
                <div className="flex shrink-0 items-center gap-1">
                  {t.manualFailed ? (
                    <span className="rounded bg-warning/20 px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-warning-fg">
                      failed
                    </span>
                  ) : null}
                  <span
                    className={
                      t.hasError
                        ? "rounded bg-danger/20 px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-danger-fg"
                        : "rounded bg-success-bg px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-success-fg/80"
                    }
                  >
                    {t.hasError ? "error" : "ok"}
                  </span>
                </div>
              </div>
              <p className="mt-0.5 truncate text-[11px] text-muted-foreground">
                {formatRelativeTime(t.startedAtNs)}
                <span className="mx-1 opacity-40">·</span>
                {t.spanCount} spans
                <span className="mx-1 opacity-40">·</span>
                <span className="font-mono">{shortId}</span>
              </p>
              <div className="mt-1.5 flex items-center gap-2">
                <div className="relative h-1.5 min-w-0 flex-1 rounded bg-surface-hover">
                  <div
                    className={
                      t.hasError
                        ? "absolute top-0 h-full rounded bg-danger/70"
                        : "absolute top-0 h-full rounded bg-accent/70"
                    }
                    style={{ left: 0, width: `${bar.width}%` }}
                  />
                </div>
                <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                  {formatDurationNs(t.durationNs)}
                </span>
              </div>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
