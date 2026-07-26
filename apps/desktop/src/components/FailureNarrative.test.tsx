import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FailureNarrativeModel } from "../lib/failureNarrative";
import { FailureNarrative } from "./FailureNarrative";

const model: FailureNarrativeModel = {
  original: {
    snapshotId: "snapshot_original",
    sourceTraceId: "0".repeat(32),
    digestSha256: "a".repeat(64),
    completeness: "complete",
  },
  branchCount: 1,
  branches: [
    {
      id: "branch_1",
      title: "Try the recorded result",
      hypothesis: "The tool result is the fault boundary.",
      changeSummary: null,
      depth: 1,
      parentId: null,
      attemptStatus: "completed",
      assessment: "diagnostic_pass",
      provenance: "edited",
      orphaned: false,
      cyclic: false,
      children: [],
    },
  ],
  actualChange: {
    revision: 2,
    changeType: "source",
    summary: "Preserve valid destinations",
    reference: "src/destinations.py",
    revisionRef: "abc123",
    digestSha256: null,
  },
  verification: {
    attemptId: "verification_1",
    purpose: "fix_verification",
    status: "passed",
    contractType: "deterministic_test",
    contractRevision: 1,
    actualChangeRevision: 2,
    boundTraceId: "1".repeat(32),
    auditState: "passed",
    compatibility: "current",
    invocationOwner: "User or coding agent",
    validatorOwner: "User or coding agent",
  },
  proof: {
    outcome: "passed",
    fixedProof: {
      id: "fixed_proof_01arz3ndektsv4rrffq69g5fav",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      attemptId: "verification_01arz3ndektsv4rrffq69g5fav",
      outcomeResultId: "outcome_result_01arz3ndektsv4rrffq69g5fav",
      failureVersion: 3,
      actor: { kind: "system", label: "Debrix" },
      fixedAt: "2026-07-26T00:00:00.000Z",
    },
    fixedNow: true,
    compatibility: "current",
  },
  regressions: [
    {
      id: "regression_1",
      name: "Destination results stay populated",
      recipeRevision: 1,
      status: "active",
      recurrenceState: "recurrence_detected",
      executionOwner: "coding_agent",
    },
  ],
};

describe("FailureNarrative", () => {
  it("renders diagnosis, ownership, proof, and recurrence with text labels", () => {
    const html = renderToStaticMarkup(
      <FailureNarrative
        model={model}
        loading={false}
        verificationError={null}
        branchLoading={false}
        branchError={null}
        onRetryVerification={() => undefined}
        onRetryBranches={() => undefined}
        onOpenBranches={() => undefined}
        onJumpTo={() => undefined}
      />,
    );
    expect(html).toContain("Diagnostic lane");
    expect(html).toContain("Diagnostic pass");
    expect(html).toContain("Diagnostic only");
    expect(html).toContain("recorded independently");
    expect(html).toContain("User or coding agent");
    expect(html).toContain("No-override audit passed");
    expect(html).toContain("Immutable Fixed receipt");
    expect(html).toContain("Recurrence detected");
    expect(html).toContain("historical Fixed proof unchanged");
    expect(html).not.toContain("npm ");
    expect(html).not.toContain("DEBRIX_VERIFICATION_TOKEN");
  });

  it("keeps branch-read recovery independent from proof content", () => {
    const html = renderToStaticMarkup(
      <FailureNarrative
        model={model}
        loading={false}
        verificationError={null}
        branchLoading={false}
        branchError="Lineage evidence could not be read."
        onRetryVerification={() => undefined}
        onRetryBranches={() => undefined}
        onOpenBranches={() => undefined}
        onJumpTo={() => undefined}
      />,
    );
    expect(html).toContain("Retry branch lineage");
    expect(html).toContain("Immutable Fixed receipt");
  });

  it("announces a verification read failure once without nesting alerts", () => {
    const html = renderToStaticMarkup(
      <FailureNarrative
        model={model}
        loading={false}
        verificationError="Pinned verification evidence could not be read."
        branchLoading={false}
        branchError={null}
        onRetryVerification={() => undefined}
        onRetryBranches={() => undefined}
        onOpenBranches={() => undefined}
        onJumpTo={() => undefined}
      />,
    );
    expect(html).toContain("Verification evidence is unavailable");
    expect(html.match(/role="alert"/g)).toHaveLength(1);
  });
});
