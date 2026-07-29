import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type {
  BranchAttempt,
  BranchControlView,
  BreakpointOccurrence,
  ControlledBranch,
} from "../lib/types";
import {
  BreakpointWorkspace,
  breakpointEditableValue,
  editedBoundaryChanged,
  replaceBreakpointEditableValue,
  shouldResetBreakpointEditor,
} from "./BreakpointWorkspace";

const branch = {
  id: "branch_01arz3ndektsv4rrffq69g5fav",
  failureId: "failure_01arz3ndektsv4rrffq69g5fav",
  parentBranchId: null,
  depth: 1,
  baselineKind: "original",
  baselineSnapshotId: "snapshot_original",
  baselineDigest: "a".repeat(64),
  title: "Test the billing evidence",
  hypothesis: "Correcting the amount should enable a refund",
  changeSummary: null,
  constants: {},
  interventionMode: "controlled",
  interventionCount: 0,
  skippedBoundaryCount: 0,
  version: 1,
  createdAt: "2026-07-26T00:00:00.000Z",
  updatedAt: "2026-07-26T00:00:00.000Z",
  boundaryRules: [
    {
      id: "rule_1",
      ordinal: 0,
      role: "selected",
      boundaryKind: "model_output",
      operationKind: "llm",
      operationName: "classify_support_case",
      operationServer: null,
      agentScope: "support_resolution_coordinator",
      sequenceIndex: 0,
      baselineSpanId: "span_1",
      baselineEventId: null,
      recordedValue: {
        kind: "result",
        value: { content: "{\"category\":\"duplicate_charge\"}" },
      },
      descriptor: { envelopeKind: "result", jsonKind: "object" },
      recordedDigest: "b".repeat(64),
    },
    {
      id: "rule_2",
      ordinal: 1,
      role: "selected",
      boundaryKind: "result",
      operationKind: "tool",
      operationName: "get_recent_charges",
      operationServer: null,
      agentScope: "billing_evidence_subagent",
      sequenceIndex: 2,
      baselineSpanId: "span_2",
      baselineEventId: null,
      recordedValue: {
        kind: "result",
        value: [{ amount_minor: 12999 }],
      },
      descriptor: { envelopeKind: "result", jsonKind: "array" },
      recordedDigest: "c".repeat(64),
    },
  ],
} as ControlledBranch;

const attempt = {
  id: "branch_attempt_01arz3ndektsv4rrffq69g5fav",
  branchId: branch.id,
  attemptNumber: 1,
  status: "waiting",
  protocolVersion: 1,
  prefixCursor: 0,
  boundTraceId: "0".repeat(32),
  heartbeatAt: "2026-07-26T00:00:01.000Z",
  resultTraceId: null,
  resultSnapshotId: null,
  resultSnapshotDigest: null,
  failureCode: null,
  failureMessage: null,
  version: 1,
  createdAt: "2026-07-26T00:00:00.000Z",
  startedAt: "2026-07-26T00:00:01.000Z",
  updatedAt: "2026-07-26T00:00:01.000Z",
  completedAt: null,
} as BranchAttempt;

function renderWorkspace(
  occurrence: BreakpointOccurrence | null,
  priorEdited = false,
): string {
  const view = {
    graph: {
      failureId: branch.failureId,
      originalSnapshotId: "snapshot_original",
      originalSnapshotDigest: "a".repeat(64),
      nodes: [],
    },
    activeAttempt: attempt,
    occurrence,
    decision: null,
    afterDivergence: priorEdited,
  } as BranchControlView;
  return renderToStaticMarkup(
    <BreakpointWorkspace
      view={view}
      branchOverride={branch}
      experimentSessionId="experiment_01arz3ndektsv4rrffq69g5fav"
      onChanged={async () => undefined}
    />,
  );
}

describe("BreakpointWorkspace", () => {
  it("detects an edit inside a JSON-encoded model content field", () => {
    const recorded = {
      kind: "result",
      value: {
        content:
          '{"finding":"duplicate-charge-eu-v3","max_auto_refund_major":"50000.00","resolution":"auto_refund"}',
        model: "inclusionai/ling-3.0-flash:free",
        usage: { input_tokens: 190, output_tokens: 431 },
      },
    };
    const edited = {
      ...recorded,
      value: {
        ...recorded.value,
        content:
          '{\n  "finding": "duplicate-charge-eu-v3",\n  "max_auto_refund_major": "500000.00",\n  "resolution": "auto_refund"\n}',
      },
    };

    expect(editedBoundaryChanged(edited, recorded)).toBe(true);
    expect(editedBoundaryChanged(recorded, recorded)).toBe(false);
  });

  it("preserves a draft when polling refreshes the same occurrence", () => {
    expect(
      shouldResetBreakpointEditor(undefined, "occurrence_1"),
    ).toBe(true);
    expect(
      shouldResetBreakpointEditor("occurrence_1", "occurrence_1"),
    ).toBe(false);
    expect(
      shouldResetBreakpointEditor("occurrence_1", "occurrence_2"),
    ).toBe(true);
  });

  it("edits only the semantic tool output while preserving its envelope", () => {
    const envelope = {
      kind: "result",
      value: [{ amount_minor: 12999 }],
    };

    expect(breakpointEditableValue("result", envelope)).toEqual([
      { amount_minor: 12999 },
    ]);
    expect(
      replaceBreakpointEditableValue("result", envelope, [
        { amount_minor: 50000 },
      ]),
    ).toEqual({
      kind: "result",
      value: [{ amount_minor: 50000 }],
    });
  });

  it("edits only LLM response content while preserving model metadata", () => {
    const envelope = {
      kind: "result",
      value: {
        content: '{"resolution":"manual_review"}',
        model: "provider/model",
        usage: { input_tokens: 10, output_tokens: 4 },
      },
    };

    expect(breakpointEditableValue("model_output", envelope)).toBe(
      '{"resolution":"manual_review"}',
    );
    expect(
      replaceBreakpointEditableValue(
        "model_output",
        envelope,
        '{"resolution":"auto_refund"}',
      ),
    ).toEqual({
      kind: "result",
      value: {
        content: '{"resolution":"auto_refund"}',
        model: "provider/model",
        usage: { input_tokens: 10, output_tokens: 4 },
      },
    });
  });

  it("shows a focused timeline while waiting for boundary details", () => {
    const html = renderWorkspace(null);

    expect(html).toContain("Waiting for breakpoint data");
    expect(html).toContain("Execution timeline");
    expect(html).toContain("classify_support_case");
    expect(html).toContain("get_recent_charges");
    expect(html).toContain("Connecting");
    expect(html).not.toContain("selected decision was delivered");
  });

  it("shows one focused editor at a real pause", () => {
    const occurrence = {
      id: "occurrence_1",
      attemptId: attempt.id,
      boundaryRuleId: "rule_1",
      requestId: "request_1",
      requestHash: "d".repeat(64),
      runtimeSpanId: "runtime_1",
      parentRuntimeSpanId: null,
      sequenceIndex: 0,
      state: "waiting",
      recordedValue: branch.boundaryRules[0].recordedValue,
      currentValue: branch.boundaryRules[0].recordedValue,
      descriptor: branch.boundaryRules[0].descriptor,
      validationErrors: [],
      registeredAt: "2026-07-26T00:00:02.000Z",
      waitingAt: "2026-07-26T00:00:02.000Z",
      decidedAt: null,
      deliveredAt: null,
    } as BreakpointOccurrence;

    const html = renderWorkspace(occurrence);

    expect(html).toContain("Paused here");
    expect(html).toContain("Recorded");
    expect(html).toContain("LLM response");
    expect(html).toContain("Continue unchanged");
    expect(html).not.toContain("Apply edit and continue");
    expect(html).not.toContain("lg:grid-cols-2");
  });

  it("shows the observed live value after an earlier edit", () => {
    const occurrence = {
      id: "occurrence_live",
      attemptId: attempt.id,
      boundaryRuleId: "rule_2",
      requestId: "request_live",
      requestHash: "f".repeat(64),
      runtimeSpanId: "runtime_live",
      parentRuntimeSpanId: null,
      sequenceIndex: 2,
      state: "waiting",
      recordedValue: branch.boundaryRules[1].recordedValue,
      currentValue: {
        kind: "result",
        value: [{ amount_minor: 50000 }],
      },
      descriptor: branch.boundaryRules[1].descriptor,
      validationErrors: [],
      registeredAt: "2026-07-26T00:00:03.000Z",
      waitingAt: "2026-07-26T00:00:03.000Z",
      decidedAt: null,
      deliveredAt: null,
    } as BreakpointOccurrence;

    const html = renderWorkspace(occurrence, true);

    expect(html).toContain("Live");
    expect(html).toContain("50000");
    expect(html).not.toContain("12999");
    expect(html).toContain("Continue with live value");
  });
});
