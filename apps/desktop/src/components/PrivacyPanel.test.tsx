import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { PrivacyChoices } from "./PrivacyPanel";

describe("default-on privacy controls", () => {
  it("describes identified analytics and exposes independent opt-outs", () => {
    const html = renderToStaticMarkup(
      <PrivacyChoices
        analyticsEnabled
        crashEnabled={false}
        onAnalyticsChange={() => undefined}
        onCrashChange={() => undefined}
        onOpenNotice={() => undefined}
        onSendTestCrash={() => undefined}
      />,
    );

    expect(html).toContain("prompts");
    expect(html).toContain("Community builds do not create an analytics identity");
    expect(html).toContain("exact Failure ID");
    expect(html).toContain("No click, screen, DOM, URL, or text capture");
    expect(html).toContain("Analytics off");
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain("Sanitized crash reports");
    expect(html).toContain("Separate opt-out");
    expect(html).toContain("Don&#x27;t share crashes");
    expect(html).not.toContain("Send test crash report");
    expect(html).not.toContain("telemetryId");
    expect(html).not.toContain("distinct_id");
  });

  it("offers an explicit test report only while crash reporting is enabled", () => {
    const html = renderToStaticMarkup(
      <PrivacyChoices
        analyticsEnabled={false}
        crashEnabled
        onAnalyticsChange={() => undefined}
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

});
