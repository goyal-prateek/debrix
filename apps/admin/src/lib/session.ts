import { queryOptions, type QueryClient } from "@tanstack/react-query";

import { adminApi, ApiError } from "@/lib/api";
import { AdminSessionSchema, type AdminSession } from "@/lib/contracts";

export const ADMIN_SESSION_QUERY_KEY = ["admin-session"] as const;
const ADMIN_SESSION_CACHE_MS = 8 * 60 * 60 * 1000;

export const sessionQueryOptions = queryOptions({
  queryKey: ADMIN_SESSION_QUERY_KEY,
  queryFn: () =>
    adminApi<AdminSession>("/auth/session", { schema: AdminSessionSchema }),
  staleTime: Number.POSITIVE_INFINITY,
  gcTime: ADMIN_SESSION_CACHE_MS,
  retry: false,
  refetchOnWindowFocus: false,
});

export function isAdminSessionExpired(
  session: AdminSession,
  now = Date.now(),
): boolean {
  const expiresAt = Date.parse(session.expiresAt);
  return !Number.isFinite(expiresAt) || expiresAt <= now;
}

export function primeAdminSession(
  queryClient: QueryClient,
  session: AdminSession,
): void {
  queryClient.setQueryData(ADMIN_SESSION_QUERY_KEY, session);
}

export function clearAdminSession(queryClient: QueryClient): void {
  queryClient.removeQueries({ queryKey: ADMIN_SESSION_QUERY_KEY, exact: true });
}

export async function getOrFetchAdminSession(
  queryClient: QueryClient,
): Promise<AdminSession> {
  const cached = queryClient.getQueryData<AdminSession>(
    ADMIN_SESSION_QUERY_KEY,
  );
  if (cached && !isAdminSessionExpired(cached)) {
    return cached;
  }
  if (cached) {
    clearAdminSession(queryClient);
  }
  const session = await queryClient.ensureQueryData(sessionQueryOptions);
  if (isAdminSessionExpired(session)) {
    clearAdminSession(queryClient);
    throw new ApiError(
      401,
      "ADMIN_SESSION_INVALID_OR_EXPIRED",
      "The admin session is invalid or expired.",
    );
  }
  return session;
}

export async function sessionIfAvailable(
  queryClient?: QueryClient,
): Promise<AdminSession | null> {
  try {
    return queryClient
      ? await getOrFetchAdminSession(queryClient)
      : await adminApi<AdminSession>("/auth/session", {
          schema: AdminSessionSchema,
        });
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      return null;
    }
    throw error;
  }
}

export function safeInternalRedirect(
  value: unknown,
  origin = window.location.origin,
): string {
  if (
    typeof value !== "string" ||
    !value.startsWith("/") ||
    value.startsWith("//")
  ) {
    return "/invitations";
  }
  try {
    const parsed = new URL(value, origin);
    if (
      parsed.origin !== origin ||
      parsed.pathname === "/login" ||
      !parsed.pathname.startsWith("/")
    ) {
      return "/invitations";
    }
    return `${parsed.pathname}${parsed.search}${parsed.hash}`;
  } catch {
    return "/invitations";
  }
}
