import { ThemeToggle } from "../theme/ThemeToggle";
import { formatBytes } from "../lib/types";

export type AppView = "observe" | "memory" | "ide";

type Props = {
  view: AppView;
  onViewChange: (view: AppView) => void;
  payloadsBytes: number;
};

function compactBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "";
  const full = formatBytes(n);
  // "12.5 KB" → "12.5K", "3 MB" → "3M"
  return full.replace(/\s+/g, "").replace(/B$/, "");
}

function ObserveIcon() {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <path d="M3 5h4v14H3z" />
      <path d="M9 9h4v10H9z" />
      <path d="M15 7h4v12h-4z" />
    </svg>
  );
}

function MemoryIcon() {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <ellipse cx="12" cy="6" rx="7" ry="3" />
      <path d="M5 6v6c0 1.7 3.1 3 7 3s7-1.3 7-3V6" />
      <path d="M5 12v6c0 1.7 3.1 3 7 3s7-1.3 7-3v-6" />
    </svg>
  );
}

function IdeIcon() {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <rect x="3" y="4" width="18" height="14" rx="2" />
      <path d="M8 21h8" />
      <path d="M12 18v3" />
      <path d="M7 9h4" />
      <path d="M7 12h6" />
    </svg>
  );
}

export function ActivityRail({ view, onViewChange, payloadsBytes }: Props) {
  const diskLabel = compactBytes(payloadsBytes);

  return (
    <aside
      className="activity-rail flex h-full w-11 shrink-0 flex-col items-center border-r border-border bg-panel py-2"
      aria-label="App navigation"
    >
      <div
        className="mb-2 flex h-8 w-8 items-center justify-center rounded-md text-xs font-semibold tracking-tight text-fg"
        title="Debrix"
        aria-hidden
      >
        D
      </div>

      <div
        role="tablist"
        aria-label="Views"
        className="flex flex-col items-center gap-1"
      >
        <button
          type="button"
          role="tab"
          id="tab-observe"
          aria-selected={view === "observe"}
          aria-controls="panel-observe"
          title="Observe (⌘1)"
          aria-label="Observe"
          onClick={() => onViewChange("observe")}
          className={
            view === "observe"
              ? "activity-rail-item activity-rail-item-active"
              : "activity-rail-item"
          }
        >
          <ObserveIcon />
        </button>

        <button
          type="button"
          role="tab"
          id="tab-memory"
          aria-selected={view === "memory"}
          aria-controls="panel-memory"
          title={
            diskLabel
              ? `Memory — ${formatBytes(payloadsBytes)} on disk (⌘2)`
              : "Memory (⌘2)"
          }
          aria-label={
            diskLabel
              ? `Memory, ${formatBytes(payloadsBytes)} on disk`
              : "Memory"
          }
          onClick={() => onViewChange("memory")}
          className={
            view === "memory"
              ? "activity-rail-item activity-rail-item-active"
              : "activity-rail-item"
          }
        >
          <MemoryIcon />
          {diskLabel ? (
            <span className="mt-0.5 max-w-[36px] truncate text-[9px] leading-none text-muted">
              {diskLabel}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          role="tab"
          id="tab-ide"
          aria-selected={view === "ide"}
          aria-controls="panel-ide"
          title="IDE connection (⌘3)"
          aria-label="IDE connection"
          onClick={() => onViewChange("ide")}
          className={
            view === "ide"
              ? "activity-rail-item activity-rail-item-active"
              : "activity-rail-item"
          }
        >
          <IdeIcon />
        </button>
      </div>

      <div className="mt-auto flex flex-col items-center pb-1">
        <ThemeToggle />
      </div>
    </aside>
  );
}
