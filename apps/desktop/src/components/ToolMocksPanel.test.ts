import { describe, expect, it } from "vitest";
import { mockRuleFormSchema } from "./ToolMocksPanel";

const validRule = {
  kind: "tool",
  name: "lookup",
  server: "",
  enabled: true,
  matchArgsText: '{"id": 1}',
  mode: "fixed",
  delayMs: "0",
  resultText: '{"found": true}',
  errorKind: "",
  errorMessage: "",
};

describe("mock rule form validation", () => {
  it("accepts structured arguments and a JSON result", () => {
    expect(mockRuleFormSchema.safeParse(validRule).success).toBe(true);
  });

  it("rejects array match arguments and invalid JSON results", () => {
    for (const change of [{ matchArgsText: "[]" }, { resultText: "unquoted" }]) {
      expect(mockRuleFormSchema.safeParse({ ...validRule, ...change }).success).toBe(false);
    }
  });

  it("rejects negative and nonnumeric delays", () => {
    for (const delayMs of ["-1", "later"]) {
      expect(mockRuleFormSchema.safeParse({ ...validRule, delayMs }).success).toBe(false);
    }
  });
});
