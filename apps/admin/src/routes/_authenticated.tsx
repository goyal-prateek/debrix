import { useQueryClient } from "@tanstack/react-query";
import {
  createFileRoute,
  Outlet,
  redirect,
  useNavigate,
  useRouter,
} from "@tanstack/react-router";
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";

import { AdminSidebar } from "@/components/admin-sidebar";
import { AuthGridBackground } from "@/components/auth-grid-background";
import { adminApi, ApiError } from "@/lib/api";
import {
  clearAdminSession,
  getOrFetchAdminSession,
  sessionQueryOptions,
} from "@/lib/session";

export const Route = createFileRoute("/_authenticated")({
  beforeLoad: async ({ context, location }) => {
    try {
      const session = await getOrFetchAdminSession(context.queryClient);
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

function AuthenticatedError({
  error,
  reset,
}: {
  error: Error;
  reset: () => void;
}) {
  return (
    <div className="verification-page">
      <div className="error-panel" role="alert">
        <h1>Admin portal unavailable</h1>
        <p>{error.message || "The protected workspace could not be loaded."}</p>
        <button
          className="button button-secondary"
          type="button"
          onClick={reset}
        >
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
  const [loggingOut, setLoggingOut] = useState(false);

  useEffect(() => {
    const expired = () => {
      clearAdminSession(queryClient);
      const current = `${window.location.pathname}${window.location.search}`;
      void navigate({
        to: "/login",
        search: { redirect: current },
        replace: true,
      });
    };
    const changed = () => {
      clearAdminSession(queryClient);
      void queryClient
        .fetchQuery(sessionQueryOptions)
        .then(() => router.invalidate())
        .catch(() => undefined);
    };
    window.addEventListener("debrix-admin-session-expired", expired);
    window.addEventListener("debrix-admin-session-changed", changed);
    return () => {
      window.removeEventListener("debrix-admin-session-expired", expired);
      window.removeEventListener("debrix-admin-session-changed", changed);
    };
  }, [navigate, queryClient, router]);

  useEffect(() => {
    const expiresIn = Date.parse(session.expiresAt) - Date.now();
    const expire = () =>
      window.dispatchEvent(new Event("debrix-admin-session-expired"));
    if (expiresIn <= 0) {
      expire();
      return;
    }
    const timeout = window.setTimeout(expire, expiresIn);
    return () => window.clearTimeout(timeout);
  }, [session.expiresAt]);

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
      <AdminSidebar
        session={session}
        loggingOut={loggingOut}
        onLogout={logout}
      />
      <main id="admin-main" className="admin-main" tabIndex={-1}>
        <Outlet />
      </main>
    </div>
  );
}
