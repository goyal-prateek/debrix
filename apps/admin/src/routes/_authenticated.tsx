import { useQueryClient } from "@tanstack/react-query";
import {
  createFileRoute,
  Link,
  Outlet,
  redirect,
  useNavigate,
  useRouter,
} from "@tanstack/react-router";
import {
  Link2,
  LogOut,
  Monitor,
  Moon,
  RefreshCw,
  Sun,
  UserCog,
  UsersRound,
} from "lucide-react";
import { useEffect, useState } from "react";

import { AuthGridBackground } from "@/components/auth-grid-background";
import { adminApi, ApiError } from "@/lib/api";
import { sessionQueryOptions } from "@/lib/session";
import { useTheme, type ThemePreference } from "@/theme";

export const Route = createFileRoute("/_authenticated")({
  beforeLoad: async ({ context, location }) => {
    try {
      const session = await context.queryClient.ensureQueryData(sessionQueryOptions);
      return { session };
    } catch (error) {
      if (!(error instanceof ApiError) || ![401, 403].includes(error.status)) {
        throw error;
      }
      throw redirect({
        to: "/login",
        search: { redirect: location.href },
        replace: true,
      });
    }
  },
  pendingMs: 0,
  pendingComponent: AdminVerificationPending,
  errorComponent: AuthenticatedError,
  component: AuthenticatedLayout,
});

function AdminVerificationPending() {
  return (
    <div className="verification-page" role="status" aria-live="polite">
      <AuthGridBackground />
      <span className="verification-mark" aria-hidden="true" />
      <p>Verifying admin session…</p>
    </div>
  );
}

function AuthenticatedError({ error, reset }: { error: Error; reset: () => void }) {
  return (
    <div className="verification-page">
      <div className="error-panel" role="alert">
        <h1>Admin portal unavailable</h1>
        <p>{error.message || "The protected workspace could not be loaded."}</p>
        <button className="button button-secondary" type="button" onClick={reset}>
          <RefreshCw size={16} aria-hidden="true" />
          Try again
        </button>
      </div>
    </div>
  );
}

function AuthenticatedLayout() {
  const { session } = Route.useRouteContext();
  const navigate = useNavigate();
  const router = useRouter();
  const queryClient = useQueryClient();
  const { preference, setPreference } = useTheme();
  const [loggingOut, setLoggingOut] = useState(false);

  useEffect(() => {
    const expired = () => {
      const current = `${window.location.pathname}${window.location.search}`;
      void navigate({
        to: "/login",
        search: { redirect: current },
        replace: true,
      });
    };
    window.addEventListener("debrix-admin-session-expired", expired);
    return () => window.removeEventListener("debrix-admin-session-expired", expired);
  }, [navigate]);

  async function logout() {
    setLoggingOut(true);
    try {
      await adminApi<void>("/auth/logout", { method: "POST", mutation: true });
    } finally {
      queryClient.clear();
      await router.navigate({ to: "/login", replace: true });
      setLoggingOut(false);
    }
  }

  return (
    <div className="admin-shell">
      <a className="skip-link" href="#admin-main">
        Skip to main content
      </a>
      <header className="topbar">
        <Link className="brand-lockup" to="/invitations" aria-label="Debrix Admin home">
          <span className="brand-wordmark">debrix</span>
          <span className="environment-label">Admin</span>
        </Link>
        <nav className="primary-nav" aria-label="Admin sections">
          <Link to="/invitations" activeProps={{ "aria-current": "page" }}>
            <Link2 size={16} aria-hidden="true" />
            Invitations
          </Link>
          <Link to="/waitlist" activeProps={{ "aria-current": "page" }}>
            <UsersRound size={16} aria-hidden="true" />
            Waitlist
          </Link>
          {session.accessLevel === "OWNER" ? (
            <Link to="/administrators" activeProps={{ "aria-current": "page" }}>
              <UserCog size={16} aria-hidden="true" />
              Administrators
            </Link>
          ) : null}
        </nav>
        <div className="admin-controls">
          <ThemeControl preference={preference} onChange={setPreference} />
          <span className="admin-identity" title={session.email}>
            {session.email}
          </span>
          <button
            className="icon-button"
            type="button"
            aria-label="Sign out"
            title="Sign out"
            disabled={loggingOut}
            onClick={logout}
          >
            <LogOut size={17} aria-hidden="true" />
          </button>
        </div>
      </header>
      <main id="admin-main" className="admin-main" tabIndex={-1}>
        <Outlet />
      </main>
    </div>
  );
}

function ThemeControl({
  preference,
  onChange,
}: {
  preference: ThemePreference;
  onChange: (value: ThemePreference) => void;
}) {
  const items = [
    { value: "light" as const, label: "Light theme", icon: Sun },
    { value: "dark" as const, label: "Dark theme", icon: Moon },
    { value: "system" as const, label: "Use system theme", icon: Monitor },
  ];
  return (
    <div className="theme-control" aria-label="Color theme">
      {items.map(({ value, label, icon: Icon }) => (
        <button
          key={value}
          type="button"
          aria-label={label}
          aria-pressed={preference === value}
          onClick={() => onChange(value)}
        >
          <Icon size={15} aria-hidden="true" />
        </button>
      ))}
    </div>
  );
}
