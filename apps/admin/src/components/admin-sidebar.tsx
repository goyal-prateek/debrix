import * as Dialog from "@radix-ui/react-dialog";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import debrixLogoDark from "@debrix/design-system/assets/debrix-logo-dark.svg";
import debrixLogoLight from "@debrix/design-system/assets/debrix-logo-light.svg";
import { Link } from "@tanstack/react-router";
import {
  Check,
  ChevronDown,
  Link2,
  LogOut,
  Menu,
  Monitor,
  Moon,
  PanelLeftClose,
  Sun,
  UserCog,
  UsersRound,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";

import type { AdminSession } from "@/lib/contracts";
import { useTheme, type ThemePreference } from "@/theme";

const SIDEBAR_STORAGE_KEY = "debrix.admin.sidebar.collapsed";

type NavItem = {
  label: string;
  to: "/invitations" | "/waitlist" | "/administrators";
  icon: LucideIcon;
};

const OPERATIONS: NavItem[] = [
  { label: "Invitations", to: "/invitations", icon: Link2 },
  { label: "Waitlist", to: "/waitlist", icon: UsersRound },
];

const ACCESS: NavItem[] = [
  { label: "Administrators", to: "/administrators", icon: UserCog },
];

function DebrixBrandMark() {
  return (
    <span className="sidebar-brand-mark" aria-hidden="true">
      <img
        className="sidebar-brand-logo sidebar-brand-logo-light"
        src={debrixLogoLight}
        alt=""
        width={512}
        height={512}
        decoding="async"
      />
      <img
        className="sidebar-brand-logo sidebar-brand-logo-dark"
        src={debrixLogoDark}
        alt=""
        width={512}
        height={512}
        decoding="async"
      />
    </span>
  );
}

function DebrixAdminBrand() {
  return (
    <span className="sidebar-brand-copy">
      <span className="sidebar-brand-heading">debrix</span>
      <span className="sidebar-brand-environment">admin</span>
    </span>
  );
}

function readCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

function storeCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(SIDEBAR_STORAGE_KEY, String(collapsed));
  } catch {
    // The sidebar remains usable when browser storage is unavailable.
  }
}

function useMediaQuery(query: string): boolean {
  const [matches, setMatches] = useState(
    () => window.matchMedia(query).matches,
  );
  useEffect(() => {
    const media = window.matchMedia(query);
    const update = (event: MediaQueryListEvent) => setMatches(event.matches);
    setMatches(media.matches);
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [query]);
  return matches;
}

function NavigationGroup({
  label,
  items,
  collapsed,
  onNavigate,
}: {
  label: string;
  items: NavItem[];
  collapsed: boolean;
  onNavigate?: () => void;
}) {
  if (!items.length) return null;
  return (
    <div className="sidebar-group">
      {!collapsed ? <p className="sidebar-group-label">{label}</p> : null}
      <nav className="sidebar-nav" aria-label={label}>
        {items.map(({ label: itemLabel, to, icon: Icon }) => (
          <Link
            key={to}
            to={to}
            className="sidebar-nav-link"
            activeProps={{ "aria-current": "page" }}
            aria-label={collapsed ? itemLabel : undefined}
            title={collapsed ? itemLabel : undefined}
            onClick={onNavigate}
          >
            <Icon size={18} strokeWidth={1.75} aria-hidden="true" />
            {!collapsed ? <span>{itemLabel}</span> : null}
          </Link>
        ))}
      </nav>
    </div>
  );
}

const THEME_OPTIONS: Array<{
  value: ThemePreference;
  label: string;
  description: string;
  icon: LucideIcon;
}> = [
  {
    value: "system",
    label: "System",
    description: "Follow this device",
    icon: Monitor,
  },
  { value: "light", label: "Light", description: "Cool off-white", icon: Sun },
  { value: "dark", label: "Dark", description: "Low-glare ink", icon: Moon },
];

function AppearanceMenu({ collapsed }: { collapsed: boolean }) {
  const { preference, resolved, setPreference } = useTheme();
  const active = THEME_OPTIONS.find((option) => option.value === preference)!;
  const ActiveIcon = active.icon;
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          className="sidebar-footer-button"
          aria-label={`Appearance: ${active.label}. Resolved ${resolved}.`}
          title={collapsed ? `Appearance: ${active.label}` : undefined}
        >
          <ActiveIcon size={18} strokeWidth={1.75} aria-hidden="true" />
          {!collapsed ? (
            <>
              <span>Appearance</span>
              <span className="sidebar-footer-value">{active.label}</span>
              <ChevronDown size={14} aria-hidden="true" />
            </>
          ) : null}
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          className="appearance-menu"
          side="right"
          align="end"
          sideOffset={8}
          collisionPadding={8}
        >
          <DropdownMenu.Label className="appearance-menu-label">
            Color scheme
          </DropdownMenu.Label>
          <DropdownMenu.RadioGroup
            value={preference}
            onValueChange={(value: string) =>
              setPreference(value as ThemePreference)
            }
          >
            {THEME_OPTIONS.map((option) => {
              const Icon = option.icon;
              return (
                <DropdownMenu.RadioItem
                  key={option.value}
                  value={option.value}
                  className="appearance-menu-item"
                >
                  <Icon size={17} strokeWidth={1.75} aria-hidden="true" />
                  <span>
                    <strong>{option.label}</strong>
                    <small>{option.description}</small>
                  </span>
                  <DropdownMenu.ItemIndicator className="appearance-menu-check">
                    <Check size={15} aria-hidden="true" />
                  </DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>
              );
            })}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

function SidebarContent({
  session,
  collapsed,
  compact,
  loggingOut,
  onCollapsedChange,
  onLogout,
  onNavigate,
}: {
  session: AdminSession;
  collapsed: boolean;
  compact: boolean;
  loggingOut: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
  onLogout: () => void;
  onNavigate?: () => void;
}) {
  const accessItems = session.accessLevel === "OWNER" ? ACCESS : [];
  return (
    <div
      className="sidebar-content"
      data-collapsed={collapsed ? "true" : "false"}
    >
      <div className="sidebar-brand-row">
        {collapsed && onCollapsedChange ? (
          <button
            className="sidebar-brand sidebar-brand-expand-control"
            type="button"
            aria-label="Expand sidebar"
            title="Expand sidebar"
            onClick={() => onCollapsedChange(false)}
          >
            <DebrixBrandMark />
          </button>
        ) : (
          <Link
            className="sidebar-brand"
            to="/invitations"
            aria-label="Debrix Admin home"
            onClick={onNavigate}
          >
            <DebrixBrandMark />
            {!collapsed ? <DebrixAdminBrand /> : null}
          </Link>
        )}
        {!compact && onCollapsedChange && !collapsed ? (
          <button
            className="sidebar-collapse-button"
            type="button"
            aria-label="Collapse sidebar"
            title="Collapse sidebar"
            onClick={() => onCollapsedChange(true)}
          >
            <PanelLeftClose size={17} aria-hidden="true" />
          </button>
        ) : null}
      </div>

      <div className="sidebar-navigation">
        <NavigationGroup
          label="Operations"
          items={OPERATIONS}
          collapsed={collapsed}
          onNavigate={onNavigate}
        />
        <NavigationGroup
          label="Access"
          items={accessItems}
          collapsed={collapsed}
          onNavigate={onNavigate}
        />
      </div>

      <div className="sidebar-footer">
        <AppearanceMenu collapsed={collapsed} />
        <div
          className="sidebar-account"
          title={
            collapsed ? `${session.email} · ${session.accessLevel}` : undefined
          }
        >
          <span className="sidebar-avatar" aria-hidden="true">
            {session.email.slice(0, 1).toUpperCase()}
          </span>
          {!collapsed ? (
            <span className="sidebar-account-copy">
              <strong>{session.email}</strong>
              <small>{session.accessLevel.toLowerCase()}</small>
            </span>
          ) : null}
        </div>
        <button
          className="sidebar-footer-button sidebar-signout"
          type="button"
          disabled={loggingOut}
          aria-label="Sign out"
          title={collapsed ? "Sign out" : undefined}
          onClick={onLogout}
        >
          <LogOut size={18} strokeWidth={1.75} aria-hidden="true" />
          {!collapsed ? (
            <span>{loggingOut ? "Signing out…" : "Sign out"}</span>
          ) : null}
        </button>
      </div>
    </div>
  );
}

export function AdminSidebar({
  session,
  loggingOut,
  onLogout,
}: {
  session: AdminSession;
  loggingOut: boolean;
  onLogout: () => void;
}) {
  const [collapsed, setCollapsed] = useState(readCollapsed);
  const [compactExpanded, setCompactExpanded] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const compact = useMediaQuery(
    "(max-width: 64rem) and (min-width: 48.001rem)",
  );
  const compactCollapsed = compact && !compactExpanded;
  const effectiveCollapsed = collapsed || compactCollapsed;

  useEffect(() => {
    if (compact) setCompactExpanded(false);
  }, [compact]);

  function changeCollapsed(next: boolean) {
    setCollapsed(next);
    setCompactExpanded(!next && compact);
    storeCollapsed(next);
  }

  return (
    <>
      <aside className="admin-sidebar" aria-label="Admin navigation">
        <SidebarContent
          session={session}
          collapsed={effectiveCollapsed}
          compact={compactCollapsed}
          loggingOut={loggingOut}
          onCollapsedChange={changeCollapsed}
          onLogout={onLogout}
        />
      </aside>

      <header className="mobile-admin-header">
        <Dialog.Root open={mobileOpen} onOpenChange={setMobileOpen}>
          <Dialog.Trigger asChild>
            <button
              className="mobile-menu-button"
              type="button"
              aria-label="Open navigation"
            >
              <Menu size={20} aria-hidden="true" />
            </button>
          </Dialog.Trigger>
          <Link
            className="mobile-brand"
            to="/invitations"
            aria-label="Debrix Admin home"
          >
            <DebrixBrandMark />
            <DebrixAdminBrand />
          </Link>
          <Dialog.Portal>
            <Dialog.Overlay className="mobile-sidebar-overlay" />
            <Dialog.Content
              className="mobile-sidebar-drawer"
              aria-describedby={undefined}
            >
              <Dialog.Title className="sr-only">Admin navigation</Dialog.Title>
              <Dialog.Close asChild>
                <button
                  className="mobile-sidebar-close"
                  type="button"
                  aria-label="Close navigation"
                >
                  <X size={19} aria-hidden="true" />
                </button>
              </Dialog.Close>
              <SidebarContent
                session={session}
                collapsed={false}
                compact
                loggingOut={loggingOut}
                onLogout={onLogout}
                onNavigate={() => setMobileOpen(false)}
              />
            </Dialog.Content>
          </Dialog.Portal>
        </Dialog.Root>
      </header>
    </>
  );
}
