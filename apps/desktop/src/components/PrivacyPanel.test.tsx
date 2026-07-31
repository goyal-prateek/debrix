import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  AnalyticsConsentChoice,
  CrashConsentChoice,
} from "./AnalyticsConsentPrompt";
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
        crashConsent="DENIED"
        onChange={() => undefined}
        onCrashChange={() => undefined}
        onOpenNotice={() => undefined}
        onSendTestCrash={() => undefined}
      />,
    );

    expect(html).toContain("prompts");
    expect(html).toContain("evidence");
    expect(html).toContain("No click, screen, DOM, URL, or text capture");
    expect(html).toContain("Don&#x27;t share");
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain("Sanitized crash reports");
    expect(html).toContain("Separate consent");
    expect(html).toContain("Don&#x27;t share crashes");
    expect(html).not.toContain("Send test crash report");
    expect(html).not.toContain("telemetryId");
    expect(html).not.toContain("distinct_id");
  });

  it("offers an explicit test report only after separate crash consent", () => {
    const html = renderToStaticMarkup(
      <PrivacyChoices
        consent="DENIED"
        crashConsent="GRANTED"
        onChange={() => undefined}
        onCrashChange={() => undefined}
        onOpenNotice={() => undefined}
        onSendTestCrash={() => undefined}
      />,
    );

    expect(html).toContain("Send test crash report");
    expect(html).toContain("exception");
    expect(html).toContain("breadcrumbs");
    expect(html).toContain("Fixed panic marker");
    expect(html).not.toContain("stackTrace");
    expect(html).not.toContain("requestBody");
  });

  it("asks for crash consent separately without making decline secondary", () => {
    const html = renderToStaticMarkup(
      <CrashConsentChoice
        onChoose={() => undefined}
        onReview={() => undefined}
      />,
    );

    expect(html).toContain("Share sanitized crashes");
    expect(html).toContain("Continue without crash reports");
    expect(html).toContain("Debrix works fully if you decline");
    expect(html).toContain('aria-labelledby="crash-consent-title"');
    expect(html).not.toContain("exception.stacktrace");
    expect(html).not.toContain("person@example.com");
  });
});
