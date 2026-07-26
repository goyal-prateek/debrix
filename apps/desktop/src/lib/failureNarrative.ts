import type {
  BranchGraph,
  BranchProvenance,
  FailureDetail,
  FailureRegressionDetail,
  FailureVerificationSetup,
  FixedProof,
  OutcomeContractType,
  OutcomeResultValue,
  RegressionRecurrenceState,
  VerificationAttempt,
  VerificationAttemptStatus,
  VerificationCompatibility,
  VerificationCompletion,
} from "./types";

export type FailureNarrativeBranch = {
  id: string;
  title: string;
  hypothesis: string;
  changeSummary: string | null;
  depth: number;
  parentId: string | null;
  attemptStatus: VerificationAttemptStatus | string | null;
  assessment: string | null;
  provenance: BranchProvenance | null;
  orphaned: boolean;
  cyclic: boolean;
  children: FailureNarrativeBranch[];
};

export type FailureNarrativeActualChange = {
  revision: number;
  changeType: string;
  summary: string;
  reference: string;
  revisionRef: string | null;
  digestSha256: string | null;
} | null;

export type FailureNarrativeVerification = {
  attemptId: string;
  purpose: "fix_verification" | "regression_rerun";
  status: VerificationAttemptStatus;
  contractType: OutcomeContractType | null;
  contractRevision: number;
  actualChangeRevision: number;
  boundTraceId: string | null;
  auditState: "not_started" | "pending" | "passed" | "failed_closed";
  compatibility: VerificationCompatibility | null;
  invocationOwner: "User or coding agent";
  validatorOwner: string;
} | null;

export type FailureNarrativeProof = {
  outcome: OutcomeResultValue | null;
  fixedProof: FixedProof | null;
  fixedNow: boolean;
  compatibility: VerificationCompatibility | null;
};

export type FailureNarrativeRegression = {
  id: string;
  name: string;
  recipeRevision: number;
  status: "active" | "archived";
  recurrenceState: RegressionRecurrenceState;
  executionOwner: "user" | "coding_agent";
};

export type FailureNarrativeModel = {
  original: {
    snapshotId: string;
    sourceTraceId: string;
    digestSha256: string;
    completeness: "complete" | "partial";
  };
  branches: FailureNarrativeBranch[];
  branchCount: number;
  actualChange: FailureNarrativeActualChange;
  verification: FailureNarrativeVerification;
  proof: FailureNarrativeProof;
  regressions: FailureNarrativeRegression[];
};

function latestAttempt(
  attempts: readonly VerificationAttempt[],
): VerificationAttempt | null {
  return (
    [...attempts].sort(
      (left, right) =>
        right.createdAt.localeCompare(left.createdAt) ||
        right.id.localeCompare(left.id),
    )[0] ?? null
  );
}

function currentActualChange(setup: FailureVerificationSetup | null) {
  const change = setup?.actualChange;
  return (
    change?.revisions.find(
      (revision) => revision.revision === change.currentRevision,
    ) ?? null
  );
}

function pinnedContractType(
  setup: FailureVerificationSetup | null,
  attempt: VerificationAttempt | null,
): OutcomeContractType | null {
  if (!attempt) return null;
  return (
    setup?.outcomeContract?.revisions.find(
      (revision) =>
        revision.contractId === attempt.contractId &&
        revision.revision === attempt.contractRevision,
    )?.contractType ?? null
  );
}

function validatorOwner(contractType: OutcomeContractType | null): string {
  if (contractType === "trace_predicate") return "Debrix closed evaluator";
  if (contractType === "human_verdict") return "Engineer";
  if (contractType) return "User or coding agent";
  return "Unavailable";
}

function auditState(
  attempt: VerificationAttempt,
): NonNullable<FailureNarrativeVerification>["auditState"] {
  if (attempt.status === "control_failed") return "failed_closed";
  if (
    attempt.status === "awaiting_result" ||
    attempt.status === "passed" ||
    attempt.status === "failed" ||
    attempt.status === "inconclusive"
  ) {
    return attempt.noOverrideAudit ? "passed" : "failed_closed";
  }
  if (attempt.status === "bound") return "pending";
  return "not_started";
}

function sortBranchIds(
  ids: readonly string[],
  nodes: Map<string, BranchGraph["nodes"][number]>,
): string[] {
  return [...ids].sort((leftId, rightId) => {
    const left = nodes.get(leftId)!.branch;
    const right = nodes.get(rightId)!.branch;
    return (
      left.createdAt.localeCompare(right.createdAt) ||
      left.id.localeCompare(right.id)
    );
  });
}

export function buildNarrativeBranches(
  graph: BranchGraph | null,
): FailureNarrativeBranch[] {
  if (!graph) return [];
  const nodes = new Map(
    graph.nodes.map((node) => [node.branch.id as string, node]),
  );
  const childIds = new Map<string | null, string[]>();
  for (const node of graph.nodes) {
    const parentId =
      node.branch.parentBranchId && nodes.has(node.branch.parentBranchId)
        ? node.branch.parentBranchId
        : null;
    const children = childIds.get(parentId) ?? [];
    children.push(node.branch.id);
    childIds.set(parentId, children);
  }

  const visited = new Set<string>();
  const visit = (
    id: string,
    ancestors: ReadonlySet<string>,
  ): FailureNarrativeBranch => {
    const node = nodes.get(id)!;
    const cyclic = ancestors.has(id);
    visited.add(id);
    const nextAncestors = new Set(ancestors);
    nextAncestors.add(id);
    const children = cyclic
      ? []
      : sortBranchIds(childIds.get(id) ?? [], nodes).map((childId) =>
          visit(childId, nextAncestors),
        );
    return {
      id,
      title: node.branch.title,
      hypothesis: node.branch.hypothesis,
      changeSummary: node.branch.changeSummary,
      depth: node.branch.depth,
      parentId: node.branch.parentBranchId,
      attemptStatus: node.latestAttempt?.status ?? null,
      assessment: node.latestAssessment?.value ?? null,
      provenance: node.latestProvenance,
      orphaned:
        node.branch.parentBranchId !== null &&
        !nodes.has(node.branch.parentBranchId),
      cyclic,
      children,
    };
  };

  const roots = sortBranchIds(childIds.get(null) ?? [], nodes).map((id) =>
    visit(id, new Set()),
  );
  for (const id of sortBranchIds([...nodes.keys()], nodes)) {
    if (!visited.has(id)) roots.push(visit(id, new Set()));
  }
  return roots;
}

export function buildFailureNarrative(input: {
  detail: FailureDetail;
  branchGraph: BranchGraph | null;
  setup: FailureVerificationSetup | null;
  attempts: readonly VerificationAttempt[];
  completion: VerificationCompletion | null;
  fixedProof: FixedProof | null;
  regressions: readonly FailureRegressionDetail[];
}): FailureNarrativeModel {
  const attempt = latestAttempt(input.attempts);
  const change = currentActualChange(input.setup);
  const contractType = pinnedContractType(input.setup, attempt);
  const branches = buildNarrativeBranches(input.branchGraph);

  return {
    original: {
      snapshotId: input.detail.snapshot.summary.id,
      sourceTraceId: input.detail.snapshot.summary.sourceTraceId,
      digestSha256: input.detail.snapshot.summary.digestSha256,
      completeness: input.detail.snapshot.summary.completeness,
    },
    branches,
    branchCount: input.branchGraph?.nodes.length ?? 0,
    actualChange: change
      ? {
          revision: change.revision,
          changeType: change.changeType,
          summary: change.summary,
          reference: change.reference,
          revisionRef: change.revisionRef,
          digestSha256: change.digestSha256,
        }
      : null,
    verification: attempt
      ? {
          attemptId: attempt.id,
          purpose: attempt.purpose,
          status: attempt.status,
          contractType,
          contractRevision: attempt.contractRevision,
          actualChangeRevision: attempt.actualChangeRevision,
          boundTraceId: attempt.boundTraceId,
          auditState: auditState(attempt),
          compatibility: input.completion?.compatibility ?? null,
          invocationOwner: "User or coding agent",
          validatorOwner: validatorOwner(contractType),
        }
      : null,
    proof: {
      outcome: input.completion?.outcomeResult.result ?? null,
      fixedProof: input.fixedProof,
      fixedNow: input.detail.failure.status === "fixed",
      compatibility: input.completion?.compatibility ?? null,
    },
    regressions: input.regressions.map((detail) => {
      const recipe =
        detail.regression.recipes.find(
          (value) => value.revision === detail.regression.currentRecipeRevision,
        ) ?? detail.regression.recipes[detail.regression.recipes.length - 1];
      return {
        id: detail.regression.id,
        name: recipe?.name ?? "Regression recipe unavailable",
        recipeRevision: detail.regression.currentRecipeRevision,
        status: detail.regression.status,
        recurrenceState: detail.recurrenceState,
        executionOwner: recipe?.executionOwner ?? "coding_agent",
      };
    }),
  };
}
