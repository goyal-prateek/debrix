import type { FailureNarrativeModel } from "./failureNarrative";

const diagnosticBranches: FailureNarrativeModel["branches"] = [
  {
    id: "branch_fixture_recorded",
    title: "Return the recorded destination list",
    hypothesis: "The live destination tool is the fault boundary.",
    changeSummary: null,
    depth: 1,
    parentId: null,
    attemptStatus: "completed",
    assessment: "diagnostic_pass",
    provenance: "recorded",
    orphaned: false,
    cyclic: false,
    children: [
      {
        id: "branch_fixture_prompt",
        title: "Require a useful non-empty answer",
        hypothesis: "The model needs a stronger result constraint.",
        changeSummary: "Edited the returned tool value",
        depth: 2,
        parentId: "branch_fixture_recorded",
        attemptStatus: "completed",
        assessment: "inconclusive",
        provenance: "edited",
        orphaned: false,
        cyclic: false,
        children: [],
      },
    ],
  },
];

export const FIXED_NARRATIVE_FIXTURE: FailureNarrativeModel = {
  original: {
    snapshotId: "failure_snapshot_fixture_original",
    sourceTraceId: "0".repeat(32),
    digestSha256: "a".repeat(64),
    completeness: "complete",
  },
  branches: diagnosticBranches,
  branchCount: 2,
  actualChange: {
    revision: 3,
    changeType: "source",
    summary: "Preserve and rank valid destination rows",
    reference: "src/destinations.py",
    revisionRef: "8c9f3d1",
    digestSha256: null,
  },
  verification: {
    attemptId: "verification_fixture_fix",
    purpose: "fix_verification",
    status: "passed",
    contractType: "deterministic_test",
    contractRevision: 2,
    actualChangeRevision: 3,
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
      failureVersion: 9,
      actor: { kind: "system", label: "Debrix" },
      fixedAt: "2026-07-26T07:00:00.000Z",
    },
    fixedNow: true,
    compatibility: "current",
  },
  regressions: [
    {
      id: "regression_fixture_destination",
      name: "Destination results stay populated",
      recipeRevision: 2,
      status: "active",
      recurrenceState: "passed",
      executionOwner: "coding_agent",
    },
  ],
};

export const STALE_NARRATIVE_FIXTURE: FailureNarrativeModel = {
  ...FIXED_NARRATIVE_FIXTURE,
  actualChange: {
    ...FIXED_NARRATIVE_FIXTURE.actualChange!,
    revision: 4,
    summary: "Preserve, rank, and deduplicate destination rows",
    revisionRef: "fd28a10",
  },
  verification: {
    ...FIXED_NARRATIVE_FIXTURE.verification!,
    actualChangeRevision: 3,
    compatibility: "stale_actual_change",
  },
  proof: {
    outcome: "passed",
    fixedProof: null,
    fixedNow: false,
    compatibility: "stale_actual_change",
  },
  regressions: [],
};

export const EMPTY_NARRATIVE_FIXTURE: FailureNarrativeModel = {
  ...FIXED_NARRATIVE_FIXTURE,
  branches: [],
  branchCount: 0,
  actualChange: null,
  verification: null,
  proof: {
    outcome: null,
    fixedProof: null,
    fixedNow: false,
    compatibility: null,
  },
  regressions: [],
};

export const RECURRENCE_NARRATIVE_FIXTURE: FailureNarrativeModel = {
  ...FIXED_NARRATIVE_FIXTURE,
  regressions: [
    {
      ...FIXED_NARRATIVE_FIXTURE.regressions[0],
      recurrenceState: "recurrence_detected",
    },
  ],
};
