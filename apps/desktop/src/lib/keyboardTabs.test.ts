import { describe, expect, it } from "vitest";
import { nextTabForKey } from "./keyboardTabs";

const tabs = ["evidence", "experiments", "verification", "audit"] as const;

describe("keyboard tab navigation", () => {
  it("wraps arrow navigation and supports Home and End", () => {
    expect(nextTabForKey(tabs, "evidence", "ArrowLeft")).toBe("audit");
    expect(nextTabForKey(tabs, "audit", "ArrowRight")).toBe("evidence");
    expect(nextTabForKey(tabs, "verification", "Home")).toBe("evidence");
    expect(nextTabForKey(tabs, "experiments", "End")).toBe("audit");
  });

  it("ignores unrelated keys", () => {
    expect(nextTabForKey(tabs, "evidence", "Enter")).toBeNull();
    expect(nextTabForKey(tabs, "evidence", "Escape")).toBeNull();
  });
});
