import { describe, expect, it } from "vitest";
import type {
  FailureEvidenceSnapshot,
  FailureEvidenceSpan,
} from "./types";
import {
  canonicalFailureSpanId,
  failureEvidenceTiming,
  failureEvidenceToSpanDetail,
  failureEvidenceToSpanRows,
  failureWorkspaceLayout,
} from "./failureEvidence";

function span(
  spanId: string,
  startTimeUnixNano: number,
  parentSpanId: string | null = null,
  overrides: Partial<FailureEvidenceSpan> = {},
): FailureEvidenceSpan {
  return {
    spanId,
    parentSpanId,
    name: `span-${spanId}`,
    kind: 1,
    debrixKind: "agent",
    statusCode: 0,
    statusMessage: null,
    startTimeUnixNano,
    endTimeUnixNano: startTimeUnixNano + 100,
    serviceName: "checkout",
    attributes: [],
    events: [],
    ...overrides,
  };
}

function snapshot(spans: FailureEvidenceSpan[]): FailureEvidenceSnapshot {
  return {
    summary: {
      id: "snapshot_01arz3ndektsv4rrffq69g5fav",
      sourceTraceId: "a".repeat(32),
      schemaVersion: 1,
      capturedAt: "2026-07-25T00:00:00.000Z",
      completeness: "complete",
      partialReasons: [],
      digestSha256: "b".repeat(64),
      spanCount: spans.length,
      attributeCount: spans.reduce(
        (total, item) => total + item.attributes.length,
        0,
      ),
      eventCount: spans.reduce(
        (total, item) => total + item.events.length,
        0,
      ),
      payloadCount: 0,
    },
    trace: {
      traceId: "a".repeat(32),
      serviceName: "checkout",
      agentName: "triage-agent",
      startedAtNs: 50,
      endedAtNs: 9_999,
      reportedSpanCount: spans.length,
      hasOtelError: true,
      manualFailed: false,
    },
    spans,
    payloadPins: [],
  };
}

describe("frozen Failure evidence adapters", () => {
  it("selects the canonical root by start time and then span ID", () => {
    const spans = [
      span("root-z", 100),
      span("child", 90, "root-z"),
      span("root-b", 50),
      span("root-a", 50),
    ];
    expect(canonicalFailureSpanId(spans)).toBe("root-a");
  });

  it("derives timing only from frozen spans", () => {
    const evidence = snapshot([
      span("root", 100, null, { endTimeUnixNano: 500 }),
      span("child", 200, "root", { endTimeUnixNano: 0 }),
    ]);
    expect(failureEvidenceTiming(evidence)).toEqual({
      startNs: 100,
      endNs: 500,
      durationNs: 400,
    });
  });

  it("preserves duplicate attributes and events by ordinal", () => {
    const evidence = snapshot([
      span("root", 100, null, {
        attributes: [
          { ordinal: 4, key: "duplicate", value: "second" },
          { ordinal: 2, key: "duplicate", value: "first" },
        ],
        events: [
          {
            ordinal: 8,
            name: "same",
            timeUnixNano: 180,
            attributes: { order: 2 },
          },
          {
            ordinal: 3,
            name: "same",
            timeUnixNano: 180,
            attributes: { order: 1 },
          },
        ],
      }),
    ]);

    expect(failureEvidenceToSpanRows(evidence)).toEqual([
      expect.objectContaining({
        spanId: "root",
        traceId: evidence.trace.traceId,
      }),
    ]);
    expect(failureEvidenceToSpanDetail(evidence, "root")).toEqual({
      span: expect.objectContaining({ spanId: "root" }),
      attributes: [
        { ordinal: 2, key: "duplicate", value: "first" },
        { ordinal: 4, key: "duplicate", value: "second" },
      ],
      events: [
        {
          ordinal: 3,
          name: "same",
          timeUnixNano: 180,
          attributesJson: '{"order":1}',
        },
        {
          ordinal: 8,
          name: "same",
          timeUnixNano: 180,
          attributesJson: '{"order":2}',
        },
      ],
    });
  });

  it("docks the inspector only when the evidence container has room", () => {
    expect(failureWorkspaceLayout(1_100)).toEqual({
      showRail: true,
      dockInspector: true,
    });
    expect(failureWorkspaceLayout(760)).toEqual({
      showRail: true,
      dockInspector: false,
    });
    expect(failureWorkspaceLayout(600)).toEqual({
      showRail: false,
      dockInspector: false,
    });
  });
});
