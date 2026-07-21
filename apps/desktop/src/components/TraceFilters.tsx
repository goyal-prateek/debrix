import type { TraceFilters } from "../lib/types";

type Props = {
  filters: TraceFilters;
  onChange: (next: TraceFilters) => void;
};

export function TraceFiltersBar({ filters, onChange }: Props) {
  return (
    <div className="flex flex-col gap-2 border-b border-border px-3 py-2.5">
      <label className="flex flex-col gap-1 text-[10px] uppercase tracking-wider text-muted-foreground">
        Agent
        <input
          type="search"
          value={filters.agentName}
          placeholder="Filter by agent…"
          onChange={(e) =>
            onChange({ ...filters, agentName: e.target.value })
          }
          className="rounded border border-border-strong bg-inset px-2 py-1 text-sm normal-case tracking-normal text-fg outline-none placeholder:text-muted-foreground/70 focus:border-ring"
        />
      </label>

      <label className="flex items-center gap-2 text-xs normal-case tracking-normal text-muted-foreground">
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
