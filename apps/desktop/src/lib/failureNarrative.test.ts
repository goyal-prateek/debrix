import { describe, expect, it } from "vitest";
import {
  buildFailureNarrative,
  buildNarrativeBranches,
} from "./failureNarrative";
import type {
  BranchGraph,
  FailureDetail,
  FailureRegressionDetail,
  FailureVerificationSetup,
  VerificationAttempt,
  VerificationCompletion,
} from "./types";

const FAILURE_ID = "failure_01arz3ndektsv4rrffq69g5fav";

const branchGraph = {
  failureId: FAILURE_ID,
  originalSnapshotId: "snapshot_original",
  originalSnapshotDigest: "a".repeat(64),
  nodes: [
    {
      branch: {
        id: "branch_01arz3ndektsv4rrffq69g5faa",
        failureId: FAILURE_ID,
        parentBranchId: null,
        depth: 1,
        baselineKind: "original",
        baselineSnapshotId: "snapshot_original",
        baselineDigest: "a".repeat(64),
        title: "Use recorded destination",
        hypothesis: "The empty tool result causes the failure.",
        changeSummary: null,
        constants: {},
        version: 1,
        createdAt: "2026-07-26T00:00:00.000Z",
        updatedAt: "2026-07-26T00:00:00.000Z",
        boundaryRules: [],
      },
      latestAttempt: {
        id: "branch_attempt_01arz3ndektsv4rrffq69g5faa",
        attemptNumber: 1,
        status: "completed",
        boundTraceId: "1".repeat(32),
        resultTraceId: "2".repeat(32),
        resultSnapshotId: "snapshot_branch_1",
        updatedAt: "2026-07-26T00:01:00.000Z",
      },
      latestProvenance: "recorded",
      latestOccurrenceState: "delivered",
      latestAssessment: {
        id: "assessment_1",
        branchId: "branch_01arz3ndektsv4rrffq69g5faa",
        attemptId: "branch_attempt_01arz3ndektsv4rrffq69g5faa",
        value: "diagnostic_pass",
        notes: null,
        actor: { kind: "desktop_user", label: "Desktop user" },
        createdAt: "2026-07-26T00:01:00.000Z",
      },
      findingCount: 1,
      compareToParentSnapshotId: "snapshot_original",
      compareToOriginalSnapshotId: "snapshot_original",
    },
    {
      branch: {
        id: "branch_01arz3ndektsv4rrffq69g5fab",
        failureId: FAILURE_ID,
        parentBranchId: "branch_01arz3ndektsv4rrffq69g5faa",
        depth: 2,
        baselineKind: "branch_result",
        baselineSnapshotId: "snapshot_branch_1",
        baselineDigest: "b".repeat(64),
        title: "Try a stricter prompt",
        hypothesis: "The prompt needs an explicit non-empty constraint.",
        changeSummary: "Edited the prompt result",
        constants: {},
        version: 1,
        createdAt: "2026-07-26T00:02:00.000Z",
        updatedAt: "2026-07-26T00:02:00.000Z",
        boundaryRules: [],
      },
      latestAttempt: null,
      latestProvenance: "edited",
      latestOccurrenceState: null,
      latestAssessment: null,
      findingCount: 0,
      compareToParentSnapshotId: "snapshot_branch_1",
      compareToOriginalSnapshotId: "snapshot_original",
    },
  ],
} as unknown as BranchGraph;

const detail = {
  failure: {
    id: FAILURE_ID,
    displayNumber: 8,
    title: "Destination result is empty",
    status: "investigating",
    ownerLabel: null,
    version: 4,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    lastActivityAt: "2026-07-26T00:00:00.000Z",
    outcomeContractState: "passed",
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
      spanCount: 1,
      attributeCount: 1,
      eventCount: 0,
      payloadCount: 0,
    },
  },
} as unknown as FailureDetail;

const setup = {
  failureId: FAILURE_ID,
  outcomeContract: {
    id: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
    failureId: FAILURE_ID,
    currentRevision: 2,
    version: 2,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    revisions: [
      {
        contractId: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
        revision: 2,
        intendedBehavior: "Return at least one destination.",
        contractType: "trace_predicate",
        definitionVersion: 1,
        definition: {
          subject: "trace",
          selector: { attribute: "app.destination_count" },
          operator: "gte",
          expected: 1,
        },
        author: { kind: "desktop_user", label: "Desktop user" },
        provenance: {},
        createdAt: "2026-07-26T00:00:00.000Z",
      },
    ],
  },
  actualChange: {
    id: "actual_change_01arz3ndektsv4rrffq69g5fav",
    failureId: FAILURE_ID,
    currentRevision: 4,
    version: 4,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    revisions: [
      {
        actualChangeId: "actual_change_01arz3ndektsv4rrffq69g5fav",
        revision: 3,
        changeType: "source",
        summary: "Preserve valid destination rows",
        details: null,
        reference: "src/destinations.py",
        revisionRef: "abc123",
        digestSha256: null,
        author: { kind: "desktop_user", label: "Desktop user" },
        provenance: {},
        createdAt: "2026-07-26T00:00:00.000Z",
      },
      {
        actualChangeId: "actual_change_01arz3ndektsv4rrffq69g5fav",
        revision: 4,
        changeType: "source",
        summary: "Preserve and rank valid destination rows",
        details: null,
        reference: "src/destinations.py",
        revisionRef: "def456",
        digestSha256: null,
        author: { kind: "desktop_user", label: "Desktop user" },
        provenance: {},
        createdAt: "2026-07-26T01:00:00.000Z",
      },
    ],
  },
  readyToArm: true,
} as FailureVerificationSetup;

const attempt = {
  id: "verification_01arz3ndektsv4rrffq69g5fav",
  failureId: FAILURE_ID,
  failureVersion: 3,
  contractId: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
  contractRevision: 2,
  actualChangeId: "actual_change_01arz3ndektsv4rrffq69g5fav",
  actualChangeRevision: 3,
  purpose: "fix_verification",
  regressionId: null,
  regressionRecipeRevision: null,
  originalSnapshotId: "snapshot_original",
  originalSnapshotDigest: "a".repeat(64),
  status: "passed",
  protocolVersion: 1,
  boundTraceId: "3".repeat(32),
  boundRuntimeSpanId: "4".repeat(16),
  sdk: {},
  noOverrideAudit: { passed: true },
  version: 4,
  failureCode: null,
  failureMessage: null,
  createdAt: "2026-07-26T00:10:00.000Z",
  boundAt: "2026-07-26T00:10:01.000Z",
  evidenceReadyAt: "2026-07-26T00:10:02.000Z",
  updatedAt: "2026-07-26T00:10:03.000Z",
  completedAt: "2026-07-26T00:10:03.000Z",
} as VerificationAttempt;

const completion = {
  attempt,
  outcomeResult: {
    id: "outcome_result_01arz3ndektsv4rrffq69g5fav",
    failureId: FAILURE_ID,
    attemptId: attempt.id,
    contractId: attempt.contractId,
    contractRevision: 2,
    result: "passed",
    validatorKind: "trace_predicate",
    validator: {},
    evidence: {},
    actor: { kind: "system", label: "Debrix" },
    evaluatedAt: "2026-07-26T00:10:03.000Z",
  },
  compatibility: "stale_actual_change",
  fixedProof: null,
  failure: detail.failure,
} as VerificationCompletion;

const regression = {
  regression: {
    id: "regression_01arz3ndektsv4rrffq69g5fav",
    failureId: FAILURE_ID,
    sourceAttemptId: attempt.id,
    sourceOutcomeResultId: completion.outcomeResult.id,
    contractId: attempt.contractId,
    contractRevision: 2,
    actualChangeId: attempt.actualChangeId,
    actualChangeRevision: 3,
    originalSnapshotId: "snapshot_original",
    originalSnapshotDigest: "a".repeat(64),
    verificationSnapshotId: "verification_snapshot_01arz3ndektsv4rrffq69g5fav",
    currentRecipeRevision: 2,
    status: "active",
    version: 2,
    createdAt: "2026-07-26T00:11:00.000Z",
    updatedAt: "2026-07-26T00:12:00.000Z",
    recipes: [
      {
        regressionId: "regression_01arz3ndektsv4rrffq69g5fav",
        revision: 2,
        name: "Destination results stay populated",
        instructions: "Invoke the original scenario.",
        entrypointRef: "tests/regression/destinations",
        executionOwner: "coding_agent",
        provenance: {},
        actor: { kind: "desktop_user", label: "Desktop user" },
        createdAt: "2026-07-26T00:12:00.000Z",
      },
    ],
  },
  recurrenceState: "recurrence_detected",
  sourceFixedProof: {},
  sourceOutcomeResult: completion.outcomeResult,
  history: [],
} as unknown as FailureRegressionDetail;

describe("Failure narrative projection", () => {
  it("preserves arbitrary-depth diagnostic lineage", () => {
    const branches = buildNarrativeBranches(branchGraph);
    expect(branches).toHaveLength(1);
    expect(branches[0]).toMatchObject({
      title: "Use recorded destination",
      assessment: "diagnostic_pass",
      provenance: "recorded",
    });
    expect(branches[0].children[0]).toMatchObject({
      title: "Try a stricter prompt",
      depth: 2,
      provenance: "edited",
    });
  });

  it("keeps a stale passing attempt separate from the current actual change", () => {
    const model = buildFailureNarrative({
      detail,
      branchGraph,
      setup,
      attempts: [attempt],
      completion,
      fixedProof: null,
      regressions: [],
    });
    expect(model.actualChange).toMatchObject({
      revision: 4,
      summary: "Preserve and rank valid destination rows",
    });
    expect(model.verification).toMatchObject({
      contractType: "trace_predicate",
      actualChangeRevision: 3,
      auditState: "passed",
      compatibility: "stale_actual_change",
      invocationOwner: "User or coding agent",
      validatorOwner: "Debrix closed evaluator",
    });
    expect(model.proof).toEqual({
      outcome: "passed",
      fixedProof: null,
      fixedNow: false,
      compatibility: "stale_actual_change",
    });
  });

  it("projects recurrence without rewriting proof state", () => {
    const model = buildFailureNarrative({
      detail: {
        ...detail,
        failure: { ...detail.failure, status: "fixed" },
      },
      branchGraph,
      setup,
      attempts: [attempt],
      completion,
      fixedProof: regression.sourceFixedProof,
      regressions: [regression],
    });
    expect(model.proof.fixedNow).toBe(true);
    expect(model.regressions).toEqual([
      expect.objectContaining({
        name: "Destination results stay populated",
        recipeRevision: 2,
        recurrenceState: "recurrence_detected",
        executionOwner: "coding_agent",
      }),
    ]);
  });
});
