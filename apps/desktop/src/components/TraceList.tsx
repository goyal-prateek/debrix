import { formatDurationNs, formatRelativeTime, spanBarPercents } from "../lib/time";
import type { TraceRow } from "../lib/types";

type Props = {
  traces: TraceRow[];
  selectedTraceId: string | null;
  onSelect: (traceId: string) => void;
};

export function TraceList({ traces, selectedTraceId, onSelect }: Props) {
  if (traces.length === 0) {
    return (
      <div className="h-full px-3 py-8 text-center text-sm text-[var(--muted)]">
        No traces yet. Run{" "}
        <code className="text-[var(--fg)]">examples/basic-agent</code> or{" "}
        <code className="text-[var(--fg)]">otlp-hello</code>.
      </div>
    );
  }

  const maxDur = Math.max(
    1,
    ...traces.map((t) => t.durationNs ?? 0).filter((n) => n > 0),
  );

  return (
    <ul className="h-full min-h-0 overflow-y-auto overflow-x-hidden">
      {traces.map((t) => {
        const selected = t.traceId === selectedTraceId;
        const dur = t.durationNs ?? 0;
        const bar = spanBarPercents(0, dur, 0, maxDur);
        const label = t.agentName ?? t.serviceName ?? "trace";
        return (
          <li key={t.traceId}>
            <button
              type="button"
              onClick={() => onSelect(t.traceId)}
              className={
                selected
                  ? "w-full border-l-2 border-[var(--accent)] bg-white/8 px-3 py-2 text-left"
                  : "w-full border-l-2 border-transparent px-3 py-2 text-left hover:bg-white/5"
              }
            >
              <div className="flex items-center justify-between gap-2">
                <span className="truncate font-mono text-[11px] text-[var(--muted)]">
                  {formatRelativeTime(t.startedAtNs)}
                </span>
                <span
                  className={
                    t.hasError
                      ? "shrink-0 rounded bg-red-500/20 px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-red-300"
                      : "shrink-0 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-emerald-300/80"
                  }
                >
                  {t.hasError ? "error" : "ok"}
                </span>
              </div>
              <div className="mt-1 flex items-center gap-2">
                <span className="truncate rounded bg-sky-500/20 px-1.5 py-0.5 text-[10px] text-sky-200">
                  {label}
                </span>
                <span className="truncate text-sm text-[var(--fg)]">
                  {t.spanCount} spans
                </span>
              </div>
              <div className="mt-1.5 flex items-center gap-2">
                <div className="relative h-1.5 min-w-0 flex-1 rounded bg-white/5">
                  <div
                    className={
                      t.hasError
                        ? "absolute top-0 h-full rounded bg-red-400/70"
                        : "absolute top-0 h-full rounded bg-[var(--accent)]/70"
                    }
                    style={{ left: 0, width: `${bar.width}%` }}
                  />
                </div>
                <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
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
