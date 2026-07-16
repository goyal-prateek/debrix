import { useEffect, useRef } from "react";

const FIELD_GUIDE: { label: string; fragment: string }[] = [
  { label: "tool spans", fragment: "debrix_kind = 'tool'" },
  { label: "llm spans", fragment: "debrix_kind = 'llm'" },
  { label: "agent spans", fragment: "debrix_kind = 'agent'" },
  { label: "errors", fragment: "has_error = 1" },
  { label: "status error", fragment: "status_code = 2" },
  { label: "by agent", fragment: "agent_name LIKE '%'" },
  { label: "by name", fragment: "name LIKE '%'" },
  { label: "by service", fragment: "service_name = ''" },
];

const RECENT_KEY = "debrix.sql.recent";

export function loadRecentSql(): string[] {
  try {
    const raw = localStorage.getItem(RECENT_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed)
      ? parsed.filter((x): x is string => typeof x === "string").slice(0, 10)
      : [];
  } catch {
    return [];
  }
}

export function pushRecentSql(clause: string): string[] {
  const trimmed = clause.trim();
  if (!trimmed) return loadRecentSql();
  const next = [trimmed, ...loadRecentSql().filter((c) => c !== trimmed)].slice(
    0,
    10,
  );
  localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  return next;
}

type Props = {
  open: boolean;
  draft: string;
  recent: string[];
  activeWhere: string | null;
  onDraftChange: (value: string) => void;
  onRecentChange: (recent: string[]) => void;
  onRun: (where: string) => void;
  onClear: () => void;
  onClose: () => void;
};

export function SqlSearchPane({
  open,
  draft,
  recent,
  activeWhere,
  onDraftChange,
  onRecentChange,
  onRun,
  onClear,
  onClose,
}: Props) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (open) {
      textareaRef.current?.focus();
      textareaRef.current?.select();
    }
  }, [open]);

  if (!open) return null;

  const appendFragment = (fragment: string) => {
    const base = draft.trim();
    onDraftChange(base ? `${base} AND ${fragment}` : fragment);
  };

  const run = () => {
    const next = pushRecentSql(draft);
    onRecentChange(next);
    onRun(draft.trim());
  };

  return (
    <div className="border-b border-white/10 bg-black/35 px-4 py-3">
      <div className="mb-2 flex items-center justify-between gap-3">
        <div className="flex items-baseline gap-2 font-mono text-xs text-[var(--muted)]">
          <span className="opacity-60">SELECT * FROM records WHERE</span>
          {activeWhere ? (
            <span className="rounded bg-[var(--accent)]/20 px-1.5 py-0.5 text-[10px] text-[var(--accent)]">
              active
            </span>
          ) : null}
        </div>
        <button
          type="button"
          onClick={onClose}
          className="text-xs text-[var(--muted)] hover:text-[var(--fg)]"
        >
          Esc
        </button>
      </div>

      <textarea
        ref={textareaRef}
        value={draft}
        onChange={(e) => onDraftChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            run();
          }
          if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          }
        }}
        rows={3}
        spellCheck={false}
        placeholder="debrix_kind = 'tool' AND has_error = 1"
        className="w-full resize-y rounded border border-white/15 bg-black/40 px-3 py-2 font-mono text-sm text-[var(--fg)] outline-none placeholder:text-[var(--muted)]/50 focus:border-[var(--accent)]"
      />

      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        <span className="mr-1 text-[10px] uppercase tracking-wider text-[var(--muted)]">
          Field Guide
        </span>
        {FIELD_GUIDE.map((f) => (
          <button
            key={f.label}
            type="button"
            onClick={() => appendFragment(f.fragment)}
            className="rounded border border-white/10 px-2 py-0.5 text-[11px] text-[var(--muted)] hover:border-white/25 hover:text-[var(--fg)]"
          >
            {f.label}
          </button>
        ))}
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={run}
          className="inline-flex items-center gap-2 rounded bg-[var(--accent)] px-3 py-1.5 text-sm font-medium text-white hover:brightness-110"
        >
          Run
          <kbd className="rounded bg-black/25 px-1.5 py-0.5 text-[10px] font-normal opacity-90">
            ⌘ Enter
          </kbd>
        </button>
        <button
          type="button"
          onClick={onClear}
          className="rounded border border-white/15 px-3 py-1.5 text-sm text-[var(--muted)] hover:border-white/30 hover:text-[var(--fg)]"
        >
          Clear
        </button>
      </div>

      {recent.length > 0 ? (
        <div className="mt-3 border-t border-white/10 pt-2">
          <p className="mb-1 text-[10px] uppercase tracking-wider text-[var(--muted)]">
            Recent
          </p>
          <ul className="flex flex-col gap-1">
            {recent.map((clause) => (
              <li key={clause}>
                <button
                  type="button"
                  onClick={() => {
                    onDraftChange(clause);
                    const next = pushRecentSql(clause);
                    onRecentChange(next);
                    onRun(clause);
                  }}
                  className="w-full truncate rounded px-2 py-1 text-left font-mono text-[11px] text-[var(--muted)] hover:bg-white/5 hover:text-[var(--fg)]"
                >
                  {clause}
                </button>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  );
}

type TriggerProps = {
  activeWhere: string | null;
  onOpen: () => void;
};

export function SqlSearchTrigger({ activeWhere, onOpen }: TriggerProps) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="flex min-w-0 flex-1 items-center gap-2 rounded border border-white/12 bg-black/25 px-3 py-1.5 text-left text-sm text-[var(--muted)] hover:border-white/25"
    >
      <span className="min-w-0 flex-1 truncate">
        {activeWhere
          ? activeWhere
          : "Search & filter with SQL…"}
      </span>
      <kbd className="shrink-0 rounded border border-white/10 px-1.5 py-0.5 text-[10px] text-[var(--muted)]">
        /
      </kbd>
    </button>
  );
}
