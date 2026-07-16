import { formatDurationNs, formatRelativeTime } from "../lib/time";
import type { TraceRow } from "../lib/types";

type Props = {
  traces: TraceRow[];
  selectedTraceId: string | null;
  onSelect: (traceId: string) => void;
};

export function TraceList({ traces, selectedTraceId, onSelect }: Props) {
  if (traces.length === 0) {
    return (
      <div className="px-3 py-8 text-center text-sm text-[var(--muted)]">
        No traces yet. Run{" "}
        <code className="text-[var(--fg)]">examples/basic-agent</code> or{" "}
        <code className="text-[var(--fg)]">otlp-hello</code>.
      </div>
    );
  }

  return (
    <ul className="overflow-auto">
      {traces.map((t) => {
        const selected = t.traceId === selectedTraceId;
        return (
          <li key={t.traceId}>
            <button
              type="button"
              onClick={() => onSelect(t.traceId)}
              className={
                selected
                  ? "w-full border-l-2 border-[var(--accent)] bg-white/8 px-3 py-2.5 text-left"
                  : "w-full border-l-2 border-transparent px-3 py-2.5 text-left hover:bg-white/5"
              }
            >
              <div className="flex items-center justify-between gap-2">
                <span className="truncate text-sm font-medium text-[var(--fg)]">
                  {t.agentName ?? t.serviceName ?? "trace"}
                </span>
                <span
                  className={
                    t.hasError
                      ? "shrink-0 text-[10px] uppercase tracking-wide text-red-300"
                      : "shrink-0 text-[10px] uppercase tracking-wide text-emerald-300/80"
                  }
                >
                  {t.hasError ? "error" : "ok"}
                </span>
              </div>
              <div className="mt-1 flex items-center justify-between gap-2 text-xs text-[var(--muted)]">
                <span>{formatRelativeTime(t.startedAtNs)}</span>
                <span>
                  {formatDurationNs(t.durationNs)} · {t.spanCount} spans
                </span>
              </div>
              <div className="mt-0.5 font-mono text-[10px] text-[var(--muted)]/70">
                {t.traceId.slice(0, 16)}…
              </div>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
