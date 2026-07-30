import { describe, expect, it } from "vitest";

import { safeInternalRedirect } from "./session";

const ORIGIN = "https://admin.debrix.io";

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
