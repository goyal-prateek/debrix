import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { AnalyticsConsentChoice } from "./AnalyticsConsentPrompt";
import { PrivacyChoices } from "./PrivacyPanel";

describe("analytics consent surfaces", () => {
  it("offers equally usable grant and decline actions without blocking copy", () => {
    const html = renderToStaticMarkup(
      <AnalyticsConsentChoice
        onChoose={() => undefined}
        onReview={() => undefined}
      />,
    );

    expect(html).toContain("Share anonymous usage");
    expect(html).toContain("Continue without sharing");
    expect(html).toContain("Debrix works fully if you decline");
    expect(html).toContain('aria-labelledby="analytics-consent-title"');
    expect(html).not.toContain("email@");
    expect(html).not.toContain("trace_");
  });

  it("describes the exact exclusions and exposes persistent revocation", () => {
    const html = renderToStaticMarkup(
      <PrivacyChoices
        consent="GRANTED"
        onChange={() => undefined}
        onOpenNotice={() => undefined}
      />,
    );

    expect(html).toContain("prompts");
    expect(html).toContain("evidence");
    expect(html).toContain("No click, screen, DOM, URL, or text capture");
    expect(html).toContain("Don&#x27;t share");
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain("Crash reporting");
    expect(html).toContain("separate consent");
    expect(html).not.toContain("telemetryId");
    expect(html).not.toContain("distinct_id");
  });
});
