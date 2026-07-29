import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FailureDetail } from "../lib/types";
import { FailureVerification } from "./FailureVerification";

describe("FailureVerification", () => {
  it("renders the compact happy path with advanced evidence preserved", () => {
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
    const html = renderToStaticMarkup(
      <FailureVerification
        detail={detail}
        onReload={async () => {
          throw new Error("not called during server render");
        }}
        onOpenBranches={() => undefined}
      />,
    );
    expect(html).toContain('aria-labelledby="verification-heading"');
    expect(html).toContain('aria-label="Verification progress"');
    expect(html).toContain("Prepared");
    expect(html).toContain("Agent running");
    expect(html).toContain("Evidence frozen");
    expect(html).toContain("Prepare verification");
    expect(html).toContain("Success predicate");
    expect(html).toContain("Actual change");
    expect(html).toContain("Agent command");
    expect(html).toContain("Prepare &amp; copy verification command");
    expect(html).toContain("Advanced options");
    expect(html).toContain("Advanced verification records and evidence");
    expect(html).toContain("Detailed verification controls");
    expect(html).toContain("Human verdict");
    expect(html).toContain("Deterministic test");
    expect(html).toContain("Trace predicate");
    expect(html).toContain("State predicate");
    expect(html).toContain("Probabilistic judge");
    expect(html).toContain("never stores or executes it");
    expect(html).toContain("User-invoked runtime");
    expect(html).not.toContain("DEBRIX_VERIFICATION_TOKEN");
  });
});
