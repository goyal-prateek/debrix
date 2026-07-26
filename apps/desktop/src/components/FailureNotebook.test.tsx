import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FailureDetail } from "../lib/types";
import { FailureNotebook } from "./FailureNotebook";

const detail = {
  failure: {
    id: "failure_01arz3ndektsv4rrffq69g5fav",
    displayNumber: 7,
    title: "Destination result is empty",
    status: "investigating",
    ownerLabel: null,
    version: 1,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    lastActivityAt: "2026-07-26T00:00:00.000Z",
    outcomeContractState: "not_defined",
  },
  snapshot: {
    summary: {
      id: "snapshot_original",
      sourceTraceId: "0".repeat(32),
      schemaVersion: 1,
      capturedAt: "2026-07-26T00:00:00.000Z",
      completeness: "complete",
      partialReasons: [],
      digestSha256: "a".repeat(64),
      spanCount: 0,
      attributeCount: 0,
      eventCount: 0,
      payloadCount: 0,
    },
    trace: {
      traceId: "0".repeat(32),
      serviceName: null,
      agentName: null,
      startedAtNs: null,
      endedAtNs: null,
      reportedSpanCount: 0,
      hasOtelError: true,
      manualFailed: false,
    },
    spans: [],
    payloadPins: [],
  },
  traceLinks: [],
  notes: [],
  hypotheses: [],
  experimentPlans: [],
  reproductions: [],
  activity: [],
} as FailureDetail;

describe("FailureNotebook", () => {
  it("contains investigation state and artifacts, not the verification flow", () => {
    const html = renderToStaticMarkup(
      <FailureNotebook
        detail={detail}
        onDetailChange={() => undefined}
        onReload={async () => detail}
        registerBeforeLeave={() => undefined}
      />,
    );
    expect(html).toContain("Investigation Details");
    expect(html).toContain("sticky top-0");
    expect(html).toContain("Notes");
    expect(html).toContain("Hypotheses");
    expect(html).toContain("Experiment Plans");
    expect(html).toContain("Activity");
    expect(html).toContain("<details");
    expect(html).not.toContain("<details open");
    expect(html.indexOf("Investigation Details")).toBeLessThan(
      html.indexOf("Notes"),
    );
    expect(html.indexOf("Notes")).toBeLessThan(html.indexOf("Hypotheses"));
    expect(html.indexOf("Hypotheses")).toBeLessThan(
      html.indexOf("Experiment Plans"),
    );
    expect(html.indexOf("Experiment Plans")).toBeLessThan(
      html.indexOf("Activity"),
    );
    expect(html).not.toContain("Verified fix");
    expect(html).not.toContain('aria-labelledby="verification-heading"');
  });
});
