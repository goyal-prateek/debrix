import { describe, expect, it } from "vitest";

import { validateNewAdminPassword } from "./password";

describe("new admin password validation", () => {
  it("accepts matching passwords and preserves spaces", () => {
    expect(
      validateNewAdminPassword("correct horse battery staple", "correct horse battery staple"),
    ).toBeNull();
  });

  it("rejects mismatches and values outside the contract", () => {
    expect(validateNewAdminPassword("short", "short")).toContain("12");
    expect(validateNewAdminPassword("long enough password", "different password")).toBe(
      "The passwords do not match.",
    );
    expect(validateNewAdminPassword("x".repeat(129), "x".repeat(129))).toContain(
      "128",
    );
  });
});
