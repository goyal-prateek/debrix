import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { verificationStatePresentation } from "../lib/failureStatePresentation";
import { FailureStateSummary } from "./FailureStateSummary";

describe("FailureStateSummary", () => {
  it("communicates state, stable code, consequence, and next action without color", () => {
    const html = renderToStaticMarkup(
      <FailureStateSummary
        headingId="verification-state"
        state={verificationStatePresentation("inconclusive")}
      />,
    );

    expect(html).toContain('role="status"');
    expect(html).toContain('aria-labelledby="verification-state"');
    expect(html).toContain("Verification inconclusive");
    expect(html).toContain("VERIFICATION_INCONCLUSIVE");
    expect(html).toContain("Blocks Fixed proof");
    expect(html).toContain("Next safe action:");
    expect(html).toContain("missing evidence");
  });
});
