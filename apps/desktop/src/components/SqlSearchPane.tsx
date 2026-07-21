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
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      textareaRef.current?.focus();
      textareaRef.current?.select();
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      const t = e.target as Node;
      if (panelRef.current && !panelRef.current.contains(t)) {
        onClose();
      }
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open, onClose]);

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
    <div
      ref={panelRef}
      role="dialog"
      aria-label="SQL filter"
      aria-modal="true"
      className="absolute top-full right-0 left-0 z-30 mt-1 max-h-[min(70vh,480px)] overflow-y-auto rounded-lg border border-border-strong bg-bg p-4 shadow-xl"
    >
      <div className="mb-2 flex items-center justify-between gap-3">
        <div className="flex items-baseline gap-2 font-mono text-xs text-muted-foreground">
          <span className="opacity-60">SELECT * FROM records WHERE</span>
          {activeWhere ? (
            <span className="rounded bg-accent/20 px-1.5 py-0.5 text-[10px] text-accent-foreground">
              active
            </span>
          ) : null}
        </div>
        <button
          type="button"
          onClick={onClose}
          className="cursor-pointer text-xs text-muted-foreground transition-colors duration-150 hover:text-fg"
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
        className="w-full resize-y rounded border border-border-strong bg-surface px-3 py-2 font-mono text-sm text-fg outline-none placeholder:text-muted-foreground/50 focus:border-ring"
      />

      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        <span className="mr-1 text-[10px] uppercase tracking-wider text-muted-foreground">
          Field Guide
        </span>
        {FIELD_GUIDE.map((f) => (
          <button
            key={f.label}
            type="button"
            onClick={() => appendFragment(f.fragment)}
            className="cursor-pointer rounded border border-border px-2 py-0.5 text-[11px] text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg"
          >
            {f.label}
          </button>
        ))}
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={run}
          className="inline-flex cursor-pointer items-center gap-2 rounded bg-accent px-3 py-1.5 text-sm font-medium text-primary-foreground transition-colors duration-150 hover:brightness-110"
        >
          Run
          <kbd className="rounded bg-surface px-1.5 py-0.5 text-[10px] font-normal opacity-90">
            ⌘ Enter
          </kbd>
        </button>
        <button
          type="button"
          onClick={onClear}
          className="cursor-pointer rounded border border-border-strong px-3 py-1.5 text-sm text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg"
        >
          Clear
        </button>
      </div>

      {recent.length > 0 ? (
        <div className="mt-3 border-t border-border pt-2">
          <p className="mb-1 text-[10px] uppercase tracking-wider text-muted-foreground">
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
                  className="w-full cursor-pointer truncate rounded px-2 py-1 text-left font-mono text-[11px] text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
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
  onClearActive?: () => void;
};

export function SqlSearchTrigger({
  activeWhere,
  onOpen,
  onClearActive,
}: TriggerProps) {
  return (
    <div className="flex min-w-0 flex-1 items-center gap-1.5">
      <button
        type="button"
        onClick={onOpen}
        className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded border border-border bg-surface px-3 py-1.5 text-left text-sm text-muted-foreground transition-colors duration-150 hover:border-border-hover"
      >
        <span className="min-w-0 flex-1 truncate">
          {activeWhere ? activeWhere : "Search & filter with SQL…"}
        </span>
        <kbd className="shrink-0 rounded border border-border px-1.5 py-0.5 text-[10px] text-muted-foreground">
          /
        </kbd>
      </button>
      {activeWhere && onClearActive ? (
        <button
          type="button"
          onClick={onClearActive}
          className="shrink-0 cursor-pointer rounded border border-ring/40 bg-accent/10 px-2 py-1 text-[11px] text-fg transition-colors duration-150 hover:bg-accent/20"
          title="Clear SQL filter"
        >
          SQL filter ×
        </button>
      ) : null}
    </div>
  );
}
