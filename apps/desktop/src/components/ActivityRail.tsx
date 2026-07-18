import { ThemeToggle } from "../theme/ThemeToggle";
import { formatBytes } from "../lib/types";

export type AppView = "observe" | "memory" | "ide" | "mocks";

type Props = {
  view: AppView;
  onViewChange: (view: AppView) => void;
  payloadsBytes: number;
  /** "OFF" when master paused / no enabled rules; else enabled-rule count. */
  mocksBadge?: string;
  /** When true, show a compact MCP-down badge under the IDE icon. */
  ideMcpDown?: boolean;
};

function compactBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "";
  const full = formatBytes(n);
  // "12.5 KB" → "12.5K", "3 MB" → "3M"
  return full.replace(/\s+/g, "").replace(/B$/, "");
}

function DebrixMark() {
  return (
    <svg
      width="22"
      height="22"
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden
    >
      <rect width="32" height="32" rx="7" fill="#0F1419" />
      <rect x="8" y="7" width="2.5" height="18" rx="1.25" fill="#3A556C" />
      <rect x="12" y="8.5" width="13" height="3.5" rx="1.75" fill="#3D9CF0" />
      <rect x="12" y="14.25" width="10" height="3.5" rx="1.75" fill="#2B7BC4" />
      <rect x="12" y="20" width="7" height="3.5" rx="1.75" fill="#215A8F" />
      <circle cx="22.5" cy="10.25" r="1.4" fill="#3DD68C" />
    </svg>
  );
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

function MocksIcon() {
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
      <path d="M12 3l7 4v6c0 4-3 7-7 8-4-1-7-4-7-8V7l7-4z" />
      <path d="M9.5 12h5" />
      <path d="M12 9.5v5" />
    </svg>
  );
}

/** Inner-loop order: Observe → IDE → Mocks → Memory (utility last). */
export function ActivityRail({
  view,
  onViewChange,
  payloadsBytes,
  mocksBadge = "OFF",
  ideMcpDown = false,
}: Props) {
  const diskLabel = compactBytes(payloadsBytes);

  return (
    <aside
      className="activity-rail flex h-full w-11 shrink-0 flex-col items-center border-r border-border bg-panel py-2"
      aria-label="App navigation"
    >
      <div
        className="mb-2 flex h-8 w-8 items-center justify-center overflow-hidden rounded-md"
        title="Debrix"
        aria-hidden
      >
        <DebrixMark />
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
          id="tab-ide"
          aria-selected={view === "ide"}
          aria-controls="panel-ide"
          title={
            ideMcpDown
              ? "IDE connection — MCP not listening (⌘2)"
              : "IDE connection (⌘2)"
          }
          aria-label={
            ideMcpDown
              ? "IDE connection, MCP not listening"
              : "IDE connection"
          }
          onClick={() => onViewChange("ide")}
          className={
            view === "ide"
              ? "activity-rail-item activity-rail-item-active"
              : "activity-rail-item"
          }
        >
          <IdeIcon />
          {ideMcpDown ? (
            <span className="mt-0.5 max-w-[36px] truncate text-[9px] leading-none text-danger-fg">
              !
            </span>
          ) : null}
        </button>

        <button
          type="button"
          role="tab"
          id="tab-mocks"
          aria-selected={view === "mocks"}
          aria-controls="panel-mocks"
          title={
            mocksBadge === "OFF"
              ? "Tool Mocks — paused or none enabled (⌘3)"
              : `Tool Mocks — ${mocksBadge} enabled (⌘3)`
          }
          aria-label={
            mocksBadge === "OFF"
              ? "Tool Mocks, off"
              : `Tool Mocks, ${mocksBadge} enabled`
          }
          onClick={() => onViewChange("mocks")}
          className={
            view === "mocks"
              ? "activity-rail-item activity-rail-item-active"
              : "activity-rail-item"
          }
        >
          <MocksIcon />
          <span className="mt-0.5 max-w-[36px] truncate text-[9px] leading-none text-muted">
            {mocksBadge}
          </span>
        </button>

        <button
          type="button"
          role="tab"
          id="tab-memory"
          aria-selected={view === "memory"}
          aria-controls="panel-memory"
          title={
            diskLabel
              ? `Memory — ${formatBytes(payloadsBytes)} on disk (⌘4)`
              : "Memory (⌘4)"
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
      </div>

      <div className="mt-auto flex flex-col items-center pb-1">
        <ThemeToggle />
      </div>
    </aside>
  );
}
