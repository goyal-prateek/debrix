import {
  Activity,
  Cable,
  CircleAlert,
  Database,
  LifeBuoy,
  PanelLeftClose,
  Palette,
  ShieldCheck,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import type { AppView } from "../app/router";
import { shortcutLabelForView } from "../app/shortcuts";
import { formatBytes } from "../lib/types";
import { useMediaQuery } from "../lib/useMediaQuery";
import { ThemeToggle } from "../theme/ThemeToggle";
import { BrandMark } from "./BrandMark";
import { cn } from "./ui/cn";

type ServiceState = "listening" | "busy" | "down";

type Props = {
  view: AppView | null;
  onViewChange: (view: AppView) => void;
  payloadsBytes: number;
  mocksBadge?: string;
  otlpState: ServiceState;
  mcpState: ServiceState;
};

type NavItem = {
  view: AppView;
  label: string;
  shortcut?: string;
  icon: LucideIcon;
};

const PRIMARY_NAV: NavItem[] = [
  {
    view: "failures",
    label: "Failures",
    shortcut: shortcutLabelForView("failures"),
    icon: CircleAlert,
  },
  {
    view: "observe",
    label: "Traces",
    shortcut: shortcutLabelForView("observe"),
    icon: Activity,
  },
  {
    view: "mocks",
    label: "Tool Mocks",
    shortcut: shortcutLabelForView("mocks"),
    icon: Wrench,
  },
  {
    view: "ide",
    label: "Connections",
    shortcut: shortcutLabelForView("ide"),
    icon: Cable,
  },
];

const SETTINGS_NAV: NavItem[] = [
  { view: "appearance", label: "Appearance", icon: Palette },
  { view: "privacy", label: "Privacy", icon: ShieldCheck },
  { view: "support", label: "Diagnostics & Support", icon: LifeBuoy },
  {
    view: "memory",
    label: "Data & Capture",
    shortcut: shortcutLabelForView("memory"),
    icon: Database,
  },
];

const COLLAPSED_KEY = "debrix.sidebar.collapsed";

function readCollapsed(): boolean {
  try {
    return localStorage.getItem(COLLAPSED_KEY) === "true";
  } catch {
    return false;
  }
}

function writeCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(COLLAPSED_KEY, String(collapsed));
  } catch {
    // A non-persistent sidebar remains fully usable.
  }
}

function ServiceDot({ state }: { state: ServiceState }) {
  return (
    <span
      className={cn(
        "h-1.5 w-1.5 shrink-0 rounded-full",
        state === "listening"
          ? "bg-verify"
          : state === "busy"
            ? "bg-warning"
            : "bg-destructive",
      )}
      aria-hidden
    />
  );
}

function NavButton({
  item,
  active,
  collapsed,
  badge,
  onClick,
}: {
  item: NavItem;
  active: boolean;
  collapsed: boolean;
  badge?: string;
  onClick: () => void;
}) {
  const Icon = item.icon;
  const compactBadge = collapsed && badge && /^\d+$/.test(badge) ? badge : null;
  const compactLabel = `${item.label}${item.shortcut ? ` (${item.shortcut})` : ""}`;

  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      aria-label={collapsed ? compactLabel : undefined}
      title={collapsed ? compactLabel : undefined}
      className={cn(
        "group relative flex h-9 w-full cursor-pointer items-center gap-2 rounded-md border px-2 text-sm transition-colors",
        active
          ? "border-border bg-sidebar-active text-foreground shadow-low"
          : "border-transparent text-muted-foreground hover:bg-surface-hover hover:text-foreground",
        collapsed && "justify-center px-0",
      )}
    >
      <Icon size={17} strokeWidth={1.75} aria-hidden />
      {!collapsed ? (
        <>
          <span className="min-w-0 flex-1 truncate text-left">
            {item.label}
          </span>
          {badge ? (
            <span className="rounded-full bg-muted px-1.5 py-0.5 font-mono text-[9px] text-muted-foreground">
              {badge}
            </span>
          ) : null}
          {item.shortcut ? (
            <kbd className="text-[10px] text-muted-foreground/70">
              {item.shortcut}
            </kbd>
          ) : null}
        </>
      ) : null}
      {compactBadge ? (
        <span
          className="absolute top-0.5 right-0.5 flex min-h-3.5 min-w-3.5 items-center justify-center rounded-full bg-foreground px-0.5 font-mono text-[8px] leading-none text-background"
          aria-hidden
        >
          {compactBadge}
        </span>
      ) : null}
    </button>
  );
}

export function AppSidebar({
  view,
  onViewChange,
  payloadsBytes,
  mocksBadge = "OFF",
  otlpState,
  mcpState,
}: Props) {
  const [collapsed, setCollapsed] = useState(readCollapsed);
  const narrowSidebar = useMediaQuery("(max-width: 1024px)");
  const effectiveCollapsed = collapsed || narrowSidebar;
  const diskLabel = payloadsBytes > 0 ? formatBytes(payloadsBytes) : undefined;

  const setSidebarCollapsed = (next: boolean) => {
    setCollapsed(next);
    writeCollapsed(next);
  };

  return (
    <aside
      className={cn(
        "app-sidebar flex h-full shrink-0 flex-col border-r border-border bg-panel p-2 transition-[width] duration-[var(--duration-normal)]",
        effectiveCollapsed ? "w-16" : "w-[var(--sidebar-width)]",
      )}
      data-collapsed={effectiveCollapsed ? "true" : "false"}
      aria-label="Application navigation"
    >
      <div className="mb-4 flex h-9 items-center gap-2 px-1">
        {effectiveCollapsed && !narrowSidebar ? (
          <button
            type="button"
            onClick={() => setSidebarCollapsed(false)}
            className="flex h-9 w-full cursor-pointer items-center justify-center rounded-md hover:bg-surface-hover"
            aria-label="Expand sidebar"
            title="Expand sidebar"
          >
            <BrandMark className="h-7 w-7" />
          </button>
        ) : effectiveCollapsed ? (
          <div
            className="flex h-9 w-full items-center justify-center"
            title="Debrix"
          >
            <BrandMark className="h-7 w-7" />
          </div>
        ) : (
          <>
            <BrandMark className="h-7 w-7" />
            <span className="sidebar-expanded-content min-w-0 flex-1 truncate font-display text-sm font-semibold tracking-tight text-foreground">
              Debrix
            </span>
            <button
              type="button"
              onClick={() => setSidebarCollapsed(true)}
              className="sidebar-expanded-content flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-surface-hover hover:text-foreground"
              aria-label="Collapse sidebar"
              title="Collapse sidebar"
            >
              <PanelLeftClose size={16} strokeWidth={1.75} />
            </button>
          </>
        )}
      </div>

      <nav className="space-y-1" aria-label="Workspace">
        {PRIMARY_NAV.map((item) => (
          <NavButton
            key={item.view}
            item={item}
            active={view === item.view}
            collapsed={effectiveCollapsed}
            badge={item.view === "mocks" ? mocksBadge : undefined}
            onClick={() => onViewChange(item.view)}
          />
        ))}
      </nav>

      <div className="mt-5 border-t border-border pt-3">
        {!effectiveCollapsed ? (
          <p className="mb-1 px-2 text-[10px] font-medium uppercase tracking-[0.14em] text-muted-foreground">
            Settings
          </p>
        ) : null}
        <nav className="space-y-1" aria-label="Settings">
          {SETTINGS_NAV.map((item) => (
            <NavButton
              key={item.view}
              item={item}
              active={view === item.view}
              collapsed={effectiveCollapsed}
              badge={item.view === "memory" ? diskLabel : undefined}
              onClick={() => onViewChange(item.view)}
            />
          ))}
        </nav>
      </div>

      <div className="mt-auto space-y-2 border-t border-border pt-3">
        {effectiveCollapsed ? (
          <div
            role="status"
            aria-label={`OTLP capture ${otlpState}. MCP service ${mcpState}.`}
            title={`OTLP: ${otlpState} · MCP: ${mcpState}`}
            className="flex h-8 items-center justify-center gap-2 rounded-md border border-border bg-surface"
          >
            <ServiceDot state={otlpState} />
            <ServiceDot state={mcpState} />
          </div>
        ) : (
          <div className="rounded-md border border-border bg-surface px-2.5 py-2">
            <div className="flex items-center gap-2 text-[11px] text-muted-foreground">
              <ServiceDot state={otlpState} />
              <span className="flex-1">OTLP capture</span>
              <span className="capitalize">{otlpState}</span>
            </div>
            <div className="mt-1.5 flex items-center gap-2 text-[11px] text-muted-foreground">
              <ServiceDot state={mcpState} />
              <span className="flex-1">MCP service</span>
              <span className="capitalize">{mcpState}</span>
            </div>
          </div>
        )}
        <ThemeToggle showLabel={!effectiveCollapsed} />
      </div>
    </aside>
  );
}
