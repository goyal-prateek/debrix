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
    <div className="flex flex-col gap-2 border-b border-border px-3 py-2.5">
      <div className="flex flex-wrap gap-1">
        {RANGES.map((r) => (
          <button
            key={r.id}
            type="button"
            onClick={() => onChange({ ...filters, timeRange: r.id })}
            className={
              filters.timeRange === r.id
                ? "rounded px-2 py-1 text-[11px] text-fg bg-accent/25 border border-accent/50"
                : "rounded px-2 py-1 text-[11px] text-muted border border-border hover:border-border-hover"
            }
          >
            {r.label}
          </button>
        ))}
      </div>

      <label className="flex flex-col gap-1 text-[10px] uppercase tracking-wider text-muted">
        Agent
        <input
          type="search"
          value={filters.agentName}
          placeholder="Filter by agent…"
          onChange={(e) =>
            onChange({ ...filters, agentName: e.target.value })
          }
          className="rounded border border-border-strong bg-inset px-2 py-1 text-sm normal-case tracking-normal text-fg outline-none placeholder:text-muted/70 focus:border-accent"
        />
      </label>

      <label className="flex items-center gap-2 text-xs normal-case tracking-normal text-muted">
        <input
          type="checkbox"
          checked={filters.failedOnly}
          onChange={(e) =>
            onChange({ ...filters, failedOnly: e.target.checked })
          }
          className="rounded border-border"
        />
        Failed only
      </label>
    </div>
  );
}
