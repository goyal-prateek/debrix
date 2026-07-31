import { queryOptions } from "@tanstack/react-query";

import { adminApi, ApiError } from "@/lib/api";
import { AdminSessionSchema, type AdminSession } from "@/lib/contracts";

export const sessionQueryOptions = queryOptions({
  queryKey: ["admin-session"],
  queryFn: () =>
    adminApi<AdminSession>("/auth/session", { schema: AdminSessionSchema }),
  staleTime: 0,
  gcTime: 0,
  retry: false,
});

export async function sessionIfAvailable(): Promise<AdminSession | null> {
  try {
    return await adminApi<AdminSession>("/auth/session", {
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
  if (typeof value !== "string" || !value.startsWith("/") || value.startsWith("//")) {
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
