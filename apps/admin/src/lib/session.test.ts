import { readFileSync } from "node:fs";
import { join } from "node:path";

import { QueryClient } from "@tanstack/react-query";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { AdminSession } from "./contracts";
import {
  clearAdminSession,
  getOrFetchAdminSession,
  isAdminSessionExpired,
  primeAdminSession,
  safeInternalRedirect,
} from "./session";

const ORIGIN = "https://admin.debrix.io";
const SESSION: AdminSession = {
  authenticated: true,
  adminId: "15a4b10b-19eb-4da7-94cb-cf64344d784c",
  email: "owner@debrix.io",
  accessLevel: "OWNER",
  expiresAt: "2030-01-01T00:00:00.000Z",
};

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("safeInternalRedirect", () => {
  it("keeps internal application paths", () => {
    expect(safeInternalRedirect("/waitlist?page=2", ORIGIN)).toBe(
      "/waitlist?page=2",
    );
  });

  it("rejects external, protocol-relative, and login destinations", () => {
    expect(safeInternalRedirect("https://evil.example/steal", ORIGIN)).toBe(
      "/invitations",
    );
    expect(safeInternalRedirect("//evil.example/steal", ORIGIN)).toBe(
      "/invitations",
    );
    expect(safeInternalRedirect("/login?redirect=/login", ORIGIN)).toBe(
      "/invitations",
    );
  });
});

describe("admin session memory cache", () => {
  it("fetches once on cold entry and reuses the session across route guards", async () => {
    const fetchMock = vi.fn().mockResolvedValue(Response.json(SESSION));
    vi.stubGlobal("fetch", fetchMock);
    const queryClient = new QueryClient();

    await expect(getOrFetchAdminSession(queryClient)).resolves.toEqual(SESSION);
    await expect(getOrFetchAdminSession(queryClient)).resolves.toEqual(SESSION);

    expect(fetchMock).toHaveBeenCalledOnce();
  });

  it("primes, expires, and clears only in-memory session metadata", async () => {
    const queryClient = new QueryClient();
    primeAdminSession(queryClient, SESSION);

    await expect(getOrFetchAdminSession(queryClient)).resolves.toEqual(SESSION);
    expect(isAdminSessionExpired(SESSION, Date.parse(SESSION.expiresAt))).toBe(
      true,
    );

    clearAdminSession(queryClient);
    expect(queryClient.getQueryData(["admin-session"])).toBeUndefined();
  });

  it("primes the cache from every successful session-issuing auth flow", () => {
    const routes = join(import.meta.dirname, "../routes");
    const login = readFileSync(join(routes, "login.tsx"), "utf8");
    const reset = readFileSync(join(routes, "reset-password.tsx"), "utf8");
    const confirm = readFileSync(join(routes, "auth.confirm.tsx"), "utf8");

    expect(
      login.match(/primeAdminSession\(queryClient, session\)/g),
    ).toHaveLength(2);
    expect(reset).toContain("primeAdminSession(queryClient, session)");
    expect(confirm).toContain("primeAdminSession(queryClient, session)");
  });
});
