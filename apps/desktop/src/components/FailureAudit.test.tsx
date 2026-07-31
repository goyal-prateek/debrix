import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { FailureAuditScopeDisclosure } from "./FailureAudit";

describe("Failure audit disclosure", () => {
  it("makes the immutable scope and exclusions explicit", () => {
    const html = renderToStaticMarkup(<FailureAuditScopeDisclosure />);

    expect(html).toContain("read-only projection");
    expect(html).toContain("immutable workflow facts");
    for (const category of [
      "prompts",
      "evidence values",
      "payload bodies",
      "paths",
      "URLs",
      "commands",
      "tokens",
      "account identity",
    ]) {
      expect(html).toContain(category);
    }
    for (const forbidden of [
      "person@example.com",
      "secret-token",
      "/Users/private",
      "https://private.example",
    ]) {
      expect(html).not.toContain(forbidden);
    }
  });
});
