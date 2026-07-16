import type { TimeRange, TraceFilters } from "../lib/types";

type Props = {
  filters: TraceFilters;
  onChange: (next: TraceFilters) => void;
};

const RANGES: { id: TimeRange; label: string }[] = [
  { id: "15m", label: "15m" },
  { id: "1h", label: "1h" },
  { id: "all", label: "All" },
];

export function TraceFiltersBar({ filters, onChange }: Props) {
  return (
    <div className="flex flex-col gap-2 border-b border-white/10 px-3 py-2.5">
      <div className="flex flex-wrap gap-1">
        {RANGES.map((r) => (
          <button
            key={r.id}
            type="button"
            onClick={() => onChange({ ...filters, timeRange: r.id })}
            className={
              filters.timeRange === r.id
                ? "rounded px-2 py-1 text-[11px] text-[var(--fg)] bg-[var(--accent)]/25 border border-[var(--accent)]/50"
                : "rounded px-2 py-1 text-[11px] text-[var(--muted)] border border-white/10 hover:border-white/25"
            }
          >
            {r.label}
          </button>
        ))}
      </div>

      <label className="flex flex-col gap-1 text-[10px] uppercase tracking-wider text-[var(--muted)]">
        Agent
        <input
          type="search"
          value={filters.agentName}
          placeholder="Filter by agent…"
          onChange={(e) =>
            onChange({ ...filters, agentName: e.target.value })
          }
          className="rounded border border-white/15 bg-black/20 px-2 py-1 text-sm normal-case tracking-normal text-[var(--fg)] outline-none placeholder:text-[var(--muted)]/70 focus:border-[var(--accent)]"
        />
      </label>
    </div>
  );
}
