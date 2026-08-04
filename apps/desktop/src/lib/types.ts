export type TraceRow = {
  traceId: string;
  serviceName?: string | null;
  agentName?: string | null;
  startedAtNs?: number | null;
  endedAtNs?: number | null;
  durationNs?: number | null;
  spanCount: number;
  hasError: boolean;
  manualFailed?: boolean;
};

export type SpanRow = {
  spanId: string;
  traceId: string;
  parentSpanId?: string | null;
  name: string;
  debrixKind?: string | null;
  statusCode: number;
  statusMessage?: string | null;
  startTimeUnixNano: number;
  endTimeUnixNano: number;
  serviceName?: string | null;
  /** `mock` | `replay` when the result was stubbed; omitted when live. */
  stub?: "mock" | "replay" | null;
};

export type ReplayTapeEntry = {
  kind: string;
  name: string;
  server?: string | null;
  sequenceIndex: number;
  outputJson: string;
  enabled?: boolean;
  spanId?: string | null;
  preview?: string | null;
};

export type ReplaySession = {
  id: string;
  sourceTraceId: string;
  failureId?: string | null;
  sourceSnapshotId?: string | null;
  sourceEvidenceDigest?: string | null;
  mode: string;
  status: string;
  resultTraceId?: string | null;
  resultSeenAt?: string | null;
  agentName?: string | null;
  tape: ReplayTapeEntry[];
  cursor: Record<string, number>;
  consumed: number;
  tapeLen: number;
  llmPinned?: number;
  llmTotal?: number;
  diffJson?: string | null;
  createdAt: string;
  startedAt?: string | null;
  updatedAt: string;
  completedAt?: string | null;
  failureCode?: string | null;
  failureMessage?: string | null;
};

export type ReplayMode = "tools_only" | "with_llm";

export type ReplayDiff = {
  summary?: string;
  sourceStatus?: string;
  resultStatus?: string | null;
  sourceErrorSummary?: string | null;
  resultErrorSummary?: string | null;
};

export function parseReplayDiff(
  raw: string | null | undefined,
): ReplayDiff | null {
  if (!raw) return null;
  try {
    const v = JSON.parse(raw) as ReplayDiff;
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
}

export type AttributeRow = {
  ordinal?: number;
  key: string;
  value: string;
};

export type SpanEventRow = {
  ordinal?: number;
  name: string;
  timeUnixNano: number;
  attributesJson?: string | null;
};

export type SpanDetail = {
  span: SpanRow;
  attributes: AttributeRow[];
  events: SpanEventRow[];
};

export type TimelineBucket = {
  startNs: number;
  endNs: number;
  count: number;
  errorCount: number;
};

export type RelativeTimeRange =
  | "5m"
  | "15m"
  | "30m"
  | "1h"
  | "6h"
  | "12h"
  | "1d"
  | "2d"
  | "7d"
  | "14d"
  | "30d";

export type TimeRange = RelativeTimeRange | "all" | "custom";

export type TraceFilters = {
  agentName: string;
  timeRange: TimeRange;
  failedOnly: boolean;
  /** Absolute bounds when `timeRange === "custom"`. */
  customFromNs: number | null;
  customToNs: number | null;
};

export type WaterfallNode = {
  span: SpanRow;
  depth: number;
  children: WaterfallNode[];
};

/** OTel StatusCode::Error */
export const STATUS_ERROR = 2;

export type HealthSnapshot = {
  lastIngestError?: string | null;
  lastPayloadError?: string | null;
  pendingIngest: number;
  payloadsBytes: number;
  dbBytes: number;
  analyticsOutboxPending?: number;
  analyticsOutboxRetrying?: number;
  analyticsOutboxFull?: boolean;
};

export type PayloadMeta = {
  sha256: string;
  path: string;
  bytes: number;
  originalBytes?: number | null;
  kind?: string | null;
  serviceName?: string | null;
  agentName?: string | null;
  traceId?: string | null;
  truncated: boolean;
};

// Private Failure domain and desktop transport contracts. Public MCP bindings
// intentionally arrive in a later Failure Workspace phase.
export type FailureId = `failure_${string}`;
export type FailureStatus = "investigating" | "paused" | "dismissed" | "fixed";
export type FailureActorKind = "desktop_user" | "ide_agent" | "system";
export type EvidenceCompleteness = "complete" | "partial";
export type FailureTraceLinkRole = "source" | "reproduction";
export type OutcomeContractState =
  "not_defined" | "defined" | "passed" | "failed" | "inconclusive";

export type FailureActor = {
  kind: FailureActorKind;
  label: string;
};

export type AuditProvenance =
  | "RECORDED"
  | "EDITED"
  | "LIVE"
  | "NOT_APPLICABLE";
export type AuditOutcome =
  | "ACCEPTED"
  | "REJECTED"
  | "PASSED"
  | "FAILED"
  | "INCONCLUSIVE"
  | "CANCELLED"
  | "CONTROL_FAILED";
export type AuditBoundaryKind =
  | "INPUT"
  | "RESULT"
  | "ERROR"
  | "MESSAGES"
  | "MODEL_OUTPUT";
export type AuditExportKind = "FAILURE_AUDIT" | "RECOVERY_DIAGNOSTICS";
export type AuditExportDisposition = "ACCEPTED" | "REJECTED";

export type AuditValidatorSummary = {
  validatorKind: string;
  executionOwner: string | null;
  producerDigest: string | null;
  runIdDigest: string | null;
  artifactRefDigest: string | null;
  modelDigest: string | null;
  sampleCount: number | null;
};

export type FailureAuditFact = {
  sequence: number;
  eventKind: string;
  subjectType: string;
  subjectId: string;
  provenance: AuditProvenance | null;
  outcome: AuditOutcome | null;
  boundaryKind: AuditBoundaryKind | null;
  decisionKind: string | null;
  payloadDigest: string | null;
  revision: number | null;
  noOverrideVerified: boolean | null;
  validator: AuditValidatorSummary | null;
  actor: FailureActor;
  occurredAt: string;
};

export type AuditExportReceipt = {
  id: string;
  exportKind: AuditExportKind;
  subjectType: string;
  subjectId: string | null;
  schemaVersion: 1;
  disposition: AuditExportDisposition;
  reportDigest: string | null;
  failureCode: string | null;
  actor: FailureActor;
  createdAt: string;
};

export type FailureAuditReport = {
  schema: "debrix.failure-audit.v1";
  schemaVersion: 1;
  generatedAt: string;
  subject: {
    failureId: FailureId;
    failureStatus: string;
    failureVersion: number;
    evidenceDigest: string;
    evidenceCompleteness: EvidenceCompleteness;
  };
  facts: FailureAuditFact[];
  priorExports: AuditExportReceipt[];
};

export type FailureAuditExport = {
  report: FailureAuditReport;
  receipt: AuditExportReceipt;
};

export type OutcomeContractType =
  | "deterministic_test"
  | "trace_predicate"
  | "state_predicate"
  | "human_verdict"
  | "probabilistic_judge";

export type DeterministicTestDefinition = {
  testRef: string;
  instructions?: string | null;
};

export type TracePredicateDefinition = {
  subject: "trace";
  selector: { attribute: string };
  operator:
    | "eq"
    | "ne"
    | "exists"
    | "not_exists"
    | "contains"
    | "gte"
    | "gt"
    | "lte"
    | "lt";
  expected?: string | number | boolean | null;
};

export type StatePredicateDefinition = {
  stateRef: string;
  expression: string;
  instructions?: string | null;
};

export type HumanVerdictDefinition = {
  instructions: string;
};

export type ProbabilisticJudgeDefinition = {
  model: string;
  rubric: string;
  threshold: number;
  samples: number;
};

export type OutcomeContractDefinitionByType = {
  deterministic_test: DeterministicTestDefinition;
  trace_predicate: TracePredicateDefinition;
  state_predicate: StatePredicateDefinition;
  human_verdict: HumanVerdictDefinition;
  probabilistic_judge: ProbabilisticJudgeDefinition;
};

export type OutcomeContractRevision = {
  [Type in OutcomeContractType]: {
    contractId: `outcome_contract_${string}`;
    revision: number;
    intendedBehavior: string;
    contractType: Type;
    definitionVersion: 1;
    definition: OutcomeContractDefinitionByType[Type];
    author: FailureActor;
    provenance: Record<string, unknown>;
    createdAt: string;
  };
}[OutcomeContractType];

export type OutcomeContract = {
  id: `outcome_contract_${string}`;
  failureId: FailureId;
  currentRevision: number;
  version: number;
  createdAt: string;
  updatedAt: string;
  revisions: OutcomeContractRevision[];
};

export type ActualChangeType =
  "source" | "prompt" | "schema" | "tool" | "model" | "policy" | "other";

export type ActualChangeRevision = {
  actualChangeId: `actual_change_${string}`;
  revision: number;
  changeType: ActualChangeType;
  summary: string;
  details: string | null;
  reference: string;
  revisionRef: string | null;
  digestSha256: string | null;
  author: FailureActor;
  provenance: Record<string, unknown>;
  createdAt: string;
};

export type ActualChange = {
  id: `actual_change_${string}`;
  failureId: FailureId;
  currentRevision: number;
  version: number;
  createdAt: string;
  updatedAt: string;
  revisions: ActualChangeRevision[];
};

export type FailureVerificationSetup = {
  failureId: FailureId;
  outcomeContract: OutcomeContract | null;
  actualChange: ActualChange | null;
  readyToArm: boolean;
};

export type PutOutcomeContractInput = {
  [Type in OutcomeContractType]: {
    failureId: FailureId;
    expectedVersion: number | null;
    intendedBehavior: string;
    contractType: Type;
    definitionVersion: 1;
    definition: OutcomeContractDefinitionByType[Type];
    provenance: Record<string, unknown>;
  };
}[OutcomeContractType];

export type PutActualChangeInput = {
  failureId: FailureId;
  expectedVersion: number | null;
  changeType: ActualChangeType;
  summary: string;
  details: string | null;
  reference: string;
  revisionRef: string | null;
  digestSha256: string | null;
  provenance: Record<string, unknown>;
};

export type VerificationMutationResult<T> = {
  value: T;
  activity: FailureActivityRevision | null;
};

export type VerificationAttemptId = `verification_${string}`;
export type VerificationSnapshotId = `verification_snapshot_${string}`;
export type OutcomeResultId = `outcome_result_${string}`;
export type FixedProofId = `fixed_proof_${string}`;
export type RegressionId = `regression_${string}`;
export type VerificationPurpose = "fix_verification" | "regression_rerun";
export type VerificationAttemptStatus =
  | "armed"
  | "bound"
  | "awaiting_result"
  | "passed"
  | "failed"
  | "inconclusive"
  | "cancelled"
  | "control_failed";

export type VerificationAttempt = {
  id: VerificationAttemptId;
  failureId: FailureId;
  failureVersion: number;
  contractId: `outcome_contract_${string}`;
  contractRevision: number;
  actualChangeId: `actual_change_${string}`;
  actualChangeRevision: number;
  purpose: VerificationPurpose;
  regressionId: RegressionId | null;
  regressionRecipeRevision: number | null;
  originalSnapshotId: string;
  originalSnapshotDigest: string;
  status: VerificationAttemptStatus;
  protocolVersion: 1;
  boundTraceId: string | null;
  boundRuntimeSpanId: string | null;
  sdk: Record<string, unknown> | null;
  noOverrideAudit: Record<string, unknown> | null;
  version: number;
  failureCode: string | null;
  failureMessage: string | null;
  createdAt: string;
  boundAt: string | null;
  evidenceReadyAt: string | null;
  updatedAt: string;
  completedAt: string | null;
};

export type VerificationLaunch = {
  attempt: VerificationAttempt;
  runToken: string;
  environment: {
    DEBRIX_VERIFICATION_ATTEMPT_ID: VerificationAttemptId;
    DEBRIX_VERIFICATION_TOKEN: string;
  };
};

export type ArmFixVerificationInput = {
  failureId: FailureId;
  expectedFailureVersion: number;
};

export type CancelVerificationAttemptInput = {
  attemptId: VerificationAttemptId;
  expectedVersion: number;
  reason: string | null;
};

export type VerificationSnapshot = {
  id: VerificationSnapshotId;
  failureId: FailureId;
  attemptId: VerificationAttemptId;
  sourceTraceId: string;
  schemaVersion: 1;
  capturedAt: string;
  canonical: Record<string, unknown>;
  digestSha256: string;
  spanCount: number;
  payloadCount: number;
};

export type OutcomeResultValue = "passed" | "failed" | "inconclusive";

export type VerificationCompatibility =
  | "current"
  | "stale_contract"
  | "stale_actual_change"
  | "stale_contract_and_actual_change";

export type OutcomeResult = {
  id: OutcomeResultId;
  failureId: FailureId;
  attemptId: VerificationAttemptId;
  contractId: `outcome_contract_${string}`;
  contractRevision: number;
  result: OutcomeResultValue;
  validatorKind: OutcomeContractType;
  validator: Record<string, unknown>;
  evidence: Record<string, unknown>;
  actor: FailureActor;
  evaluatedAt: string;
};

export type FixedProof = {
  id: FixedProofId;
  failureId: FailureId;
  attemptId: VerificationAttemptId;
  outcomeResultId: OutcomeResultId;
  failureVersion: number;
  actor: FailureActor;
  fixedAt: string;
};

export type RegressionStatus = "active" | "archived";

export type RegressionRecurrenceState =
  | "not_run"
  | "armed"
  | "bound"
  | "awaiting_result"
  | "passed"
  | "inconclusive"
  | "cancelled"
  | "control_failed"
  | "recurrence_detected"
  | "failed_historical";

export type RegressionRecipeInput = {
  name: string;
  instructions: string;
  entrypointRef: string | null;
  executionOwner: ExternalExecutionOwner;
  provenance: Record<string, unknown>;
};

export type RegressionRecipeRevision = {
  regressionId: RegressionId;
  revision: number;
  name: string;
  instructions: string;
  entrypointRef: string | null;
  executionOwner: ExternalExecutionOwner;
  provenance: Record<string, unknown>;
  actor: FailureActor;
  createdAt: string;
};

export type FailureRegression = {
  id: RegressionId;
  failureId: FailureId;
  sourceAttemptId: VerificationAttemptId;
  sourceOutcomeResultId: OutcomeResultId;
  contractId: `outcome_contract_${string}`;
  contractRevision: number;
  actualChangeId: `actual_change_${string}`;
  actualChangeRevision: number;
  originalSnapshotId: string;
  originalSnapshotDigest: string;
  verificationSnapshotId: VerificationSnapshotId;
  currentRecipeRevision: number;
  status: RegressionStatus;
  version: number;
  createdAt: string;
  updatedAt: string;
  recipes: RegressionRecipeRevision[];
};

export type RegressionRerunHistory = {
  attempt: VerificationAttempt;
  outcomeResult: OutcomeResult | null;
  compatibility: VerificationCompatibility | null;
  currentRecipe: boolean;
};

export type FailureRegressionDetail = {
  regression: FailureRegression;
  recurrenceState: RegressionRecurrenceState;
  sourceFixedProof: FixedProof;
  sourceOutcomeResult: OutcomeResult;
  history: RegressionRerunHistory[];
};

export type GenerateRegressionInput = {
  sourceAttemptId: VerificationAttemptId;
  recipe: RegressionRecipeInput;
};

export type ReviseRegressionRecipeInput = {
  regressionId: RegressionId;
  expectedVersion: number;
  recipe: RegressionRecipeInput;
};

export type ArchiveRegressionInput = {
  regressionId: RegressionId;
  expectedVersion: number;
};

export type StartRegressionRerunInput = {
  regressionId: RegressionId;
  expectedVersion: number;
};

export type RegressionLaunch = {
  regression: FailureRegression;
  recipe: RegressionRecipeRevision;
  launch: VerificationLaunch;
};

export type SubmitHumanVerdictInput = {
  attemptId: VerificationAttemptId;
  expectedAttemptVersion: number;
  verdict: OutcomeResultValue;
  notes: string | null;
};

export type ExternalExecutionOwner = "user" | "coding_agent";

export type ExternalValidatorProvenance = {
  executionOwner: ExternalExecutionOwner;
  producer: string;
  runId: string;
  artifactRef: string;
  observedAt: string | null;
  metadata: Record<string, unknown>;
};

export type ExternalValidatorSubmission =
  | {
      validatorKind: "deterministic_test";
      result: OutcomeResultValue;
      testRef: string;
      summary: string;
      assertionRef: string | null;
      exitCode: number | null;
      provenance: ExternalValidatorProvenance;
    }
  | {
      validatorKind: "state_predicate";
      result: OutcomeResultValue;
      stateRef: string;
      assertionRef: string;
      summary: string;
      provenance: ExternalValidatorProvenance;
    }
  | {
      validatorKind: "probabilistic_judge";
      model: string;
      scores: number[];
      inconclusiveReason: string | null;
      provenance: ExternalValidatorProvenance;
    };

export type SubmitExternalValidatorResultInput = {
  attemptId: VerificationAttemptId;
  expectedAttemptVersion: number;
  submission: ExternalValidatorSubmission;
};

export type EvaluateTracePredicateInput = {
  attemptId: VerificationAttemptId;
  expectedAttemptVersion: number;
};

export type VerificationCompletion = {
  attempt: VerificationAttempt;
  outcomeResult: OutcomeResult;
  compatibility: VerificationCompatibility;
  fixedProof: FixedProof | null;
  failure: Failure;
};

export type Failure = {
  id: FailureId;
  displayNumber: number;
  title: string;
  status: FailureStatus;
  ownerLabel: string | null;
  version: number;
  createdAt: string;
  updatedAt: string;
  lastActivityAt: string;
  outcomeContractState: OutcomeContractState;
};

export type FailureSummary = Failure & {
  sourceTraceId: string;
  evidenceCompleteness: EvidenceCompleteness;
};

export type FailureEvidenceSnapshotSummary = {
  id: string;
  sourceTraceId: string;
  schemaVersion: 1;
  capturedAt: string;
  completeness: EvidenceCompleteness;
  partialReasons: string[];
  digestSha256: string;
  spanCount: number;
  attributeCount: number;
  eventCount: number;
  payloadCount: number;
};

export type FailureEvidenceTrace = {
  traceId: string;
  serviceName: string | null;
  agentName: string | null;
  startedAtNs: number | null;
  endedAtNs: number | null;
  reportedSpanCount: number;
  hasOtelError: boolean;
  manualFailed: boolean;
};

export type FailureEvidenceAttribute = {
  ordinal: number;
  key: string;
  value: string;
};

export type FailureEvidenceEvent = {
  ordinal: number;
  name: string;
  timeUnixNano: number;
  attributes: unknown | null;
};

export type FailureEvidenceSpan = {
  spanId: string;
  parentSpanId: string | null;
  name: string;
  kind: number;
  debrixKind: string | null;
  statusCode: number;
  statusMessage: string | null;
  startTimeUnixNano: number;
  endTimeUnixNano: number;
  serviceName: string | null;
  attributes: FailureEvidenceAttribute[];
  events: FailureEvidenceEvent[];
};

export type FailureEvidencePayloadPin = {
  sha256: string;
  kind: string | null;
  serviceName: string | null;
  agentName: string | null;
  bytes: number;
  originalBytes: number | null;
  truncated: boolean;
};

export type FailurePayloadChunk = {
  offset: number;
  text: string;
  nextOffset: number;
  totalBytes: number;
  done: boolean;
};

export type FailureEvidenceSnapshot = {
  summary: FailureEvidenceSnapshotSummary;
  trace: FailureEvidenceTrace;
  spans: FailureEvidenceSpan[];
  payloadPins: FailureEvidencePayloadPin[];
};

export type FailureTraceLink = {
  id: string;
  failureId: FailureId;
  role: FailureTraceLinkRole;
  traceId: string;
  replaySessionId: string | null;
  createdAt: string;
};

export type FailureNote = {
  id: string;
  failureId: FailureId;
  body: string;
  version: number;
  createdAt: string;
  updatedAt: string;
};

export type FailureHypothesis = {
  id: string;
  failureId: FailureId;
  statement: string;
  version: number;
  createdAt: string;
  updatedAt: string;
};

export type FailureExperimentPlan = {
  id: string;
  failureId: FailureId;
  description: string;
  version: number;
  createdAt: string;
  updatedAt: string;
};

export type FailureActivityRevision = {
  id: string;
  failureId: FailureId;
  sequence: number;
  eventKind: string;
  subjectType: string;
  subjectId: string;
  before: unknown | null;
  after: unknown | null;
  actor: FailureActor;
  occurredAt: string;
};

export type FailureMutationResult<T> = {
  value: T;
  activity: FailureActivityRevision | null;
};

export type FailureDetail = {
  failure: Failure;
  snapshot: FailureEvidenceSnapshot;
  traceLinks: FailureTraceLink[];
  notes: FailureNote[];
  hypotheses: FailureHypothesis[];
  experimentPlans: FailureExperimentPlan[];
  reproductions: FailureReproductionAttempt[];
  activity: FailureActivityRevision[];
};

export type FailureReproductionStatus =
  "armed" | "running" | "completed" | "cancelled" | "failed";

export type ReproductionStatusComparison = {
  summary: string | null;
  sourceStatus: string | null;
  resultStatus: string | null;
  sourceErrorSummary: string | null;
  resultErrorSummary: string | null;
};

export type FailureReproductionAttempt = {
  replaySessionId: string;
  failureId: FailureId;
  sourceTraceId: string;
  sourceSnapshotId: string;
  sourceEvidenceDigest: string;
  mode: ReplayMode;
  status: FailureReproductionStatus;
  consumed: number;
  tapeLen: number;
  llmPinned: number;
  llmTotal: number;
  resultTraceId: string | null;
  resultTraceAvailable: boolean;
  resultWasAvailable: boolean;
  resultTraceStartedAtNs: number | null;
  createdAt: string;
  startedAt: string | null;
  updatedAt: string;
  completedAt: string | null;
  failureCode: string | null;
  failureMessage: string | null;
  statusComparison: ReproductionStatusComparison | null;
};

export type FailureReproductionPreviewEntry = {
  kind: string;
  name: string;
  server: string | null;
  sequenceIndex: number;
  spanId: string | null;
  preview: string | null;
};

export type FailureReproductionPreview = {
  failureId: FailureId;
  sourceSnapshotId: string;
  sourceEvidenceDigest: string;
  mode: ReplayMode;
  entries: FailureReproductionPreviewEntry[];
  llmTotal: number;
};

export type BranchId = `branch_${string}`;
export type BranchAttemptId = `branch_attempt_${string}`;
export type BranchBaselineKind = "original" | "branch_result";
export type BranchInterventionMode = "controlled" | "compound";
export type BranchBoundaryRole = "selected" | "frozen";
export type BranchBoundaryKind =
  "input" | "result" | "error" | "messages" | "model_output";
export type BranchOperationKind = "tool" | "mcp" | "llm";
export type BranchAttemptStatus =
  | "armed"
  | "replaying"
  | "waiting"
  | "running_live"
  | "completed"
  | "cancelled"
  | "failed";
export type BranchProvenance = "recorded" | "edited" | "live";
export type BranchOccurrenceState =
  | "registered"
  | "waiting"
  | "decided"
  | "delivered"
  | "cancelled"
  | "control_failed";
export type BranchDecisionKind = "return" | "invoke" | "cancel";

export type BranchBoundaryRule = {
  id: string;
  ordinal: number;
  role: BranchBoundaryRole;
  boundaryKind: BranchBoundaryKind;
  operationKind: BranchOperationKind;
  operationName: string;
  operationServer: string | null;
  agentScope: string | null;
  sequenceIndex: number;
  baselineSpanId: string;
  baselineEventId: string | null;
  recordedValue: unknown;
  descriptor: Record<string, unknown>;
  recordedDigest: string;
};

export type ControlledBranch = {
  id: BranchId;
  failureId: FailureId;
  parentBranchId: BranchId | null;
  depth: number;
  baselineKind: BranchBaselineKind;
  baselineSnapshotId: string;
  baselineDigest: string;
  title: string;
  hypothesis: string;
  changeSummary: string | null;
  constants: Record<string, unknown>;
  interventionMode: BranchInterventionMode;
  interventionCount: number;
  skippedBoundaryCount: number;
  version: number;
  createdAt: string;
  updatedAt: string;
  boundaryRules: BranchBoundaryRule[];
};

export type BranchAttemptSummary = {
  id: BranchAttemptId;
  attemptNumber: number;
  status: BranchAttemptStatus;
  boundTraceId: string | null;
  resultTraceId: string | null;
  resultSnapshotId: string | null;
  updatedAt: string;
};

export type BranchGraphNode = {
  branch: ControlledBranch;
  latestAttempt: BranchAttemptSummary | null;
  latestProvenance: BranchProvenance | null;
  latestOccurrenceState: BranchOccurrenceState | null;
  latestAssessment: BranchAssessment | null;
  findingCount: number;
  compareToParentSnapshotId: string;
  compareToOriginalSnapshotId: string;
};

export type BranchGraph = {
  failureId: FailureId;
  originalSnapshotId: string;
  originalSnapshotDigest: string;
  nodes: BranchGraphNode[];
};

export type BranchAttempt = {
  id: BranchAttemptId;
  branchId: BranchId;
  attemptNumber: number;
  status: BranchAttemptStatus;
  protocolVersion: number;
  prefixCursor: number;
  boundTraceId: string | null;
  heartbeatAt: string | null;
  resultTraceId: string | null;
  resultSnapshotId: string | null;
  resultSnapshotDigest: string | null;
  failureCode: string | null;
  failureMessage: string | null;
  version: number;
  createdAt: string;
  startedAt: string | null;
  updatedAt: string;
  completedAt: string | null;
};

export type BreakpointOccurrence = {
  id: string;
  attemptId: BranchAttemptId;
  boundaryRuleId: string;
  requestId: string;
  requestHash: string;
  runtimeSpanId: string;
  parentRuntimeSpanId: string | null;
  sequenceIndex: number;
  state: BranchOccurrenceState;
  recordedValue: unknown;
  currentValue: unknown;
  descriptor: Record<string, unknown>;
  validationErrors: string[];
  registeredAt: string;
  waitingAt: string | null;
  decidedAt: string | null;
  deliveredAt: string | null;
};

export type BranchDecision = {
  id: string;
  occurrenceId: string;
  kind: BranchDecisionKind;
  provenance: BranchProvenance | null;
  payload: unknown;
  payloadDigest: string;
  actor: FailureActor;
  createdAt: string;
};

export type BranchOccurrenceRecord = {
  occurrence: BreakpointOccurrence;
  decision: BranchDecision | null;
};

export type BranchAttemptRecord = {
  attempt: BranchAttempt;
  occurrences: BranchOccurrenceRecord[];
};

export type BranchWorkspaceNode = {
  branch: ControlledBranch;
  attempts: BranchAttemptRecord[];
  assessments: BranchAssessment[];
  findings: BranchFinding[];
};

export type BranchComparisonTarget = "parent" | "original";
export type BranchComparisonAvailability = "pending" | "unavailable" | "ready";
export type BranchComparisonChange =
  "unchanged" | "changed" | "added" | "removed";

export type BranchComparisonOutputSummary = {
  jsonKind: string;
  preview: string;
  digestSha256: string;
  bytes: number;
};

export type BranchComparisonStep = {
  semanticKey: string;
  debrixKind: string | null;
  name: string;
  server: string | null;
  serviceName: string | null;
  agentPath: string[];
  occurrence: number;
  statusCode: number;
  statusMessage: string | null;
  provenance: BranchProvenance | null;
  output: BranchComparisonOutputSummary | null;
  spanId: string;
};

export type BranchComparisonPathRow = {
  change: BranchComparisonChange;
  baselineIndex: number | null;
  resultIndex: number | null;
  baseline: BranchComparisonStep | null;
  result: BranchComparisonStep | null;
};

export type BranchComparison = {
  schema: "debrix.branch-comparison.v1";
  schemaVersion: 1;
  availability: BranchComparisonAvailability;
  unavailableReason: string | null;
  failureId: FailureId;
  branchId: BranchId;
  target: BranchComparisonTarget;
  hypothesis: string;
  changeSummary: string | null;
  interventionMode: BranchInterventionMode;
  interventionCount: number;
  skippedBoundaryCount: number;
  intervention: {
    boundaryRuleId: string;
    boundaryKind: BranchBoundaryKind;
    operationKind: BranchOperationKind;
    operationName: string;
    sequenceIndex: number;
    recordedValue: unknown;
    resolvedValue: unknown | null;
    decisionKind: BranchDecisionKind | null;
    provenance: BranchProvenance | null;
    frozenRuleCount: number;
    frozenRules: {
      boundaryRuleId: string;
      boundaryKind: BranchBoundaryKind;
      operationKind: BranchOperationKind;
      operationName: string;
      sequenceIndex: number;
      recordedDigest: string;
    }[];
    constants: Record<string, unknown>;
  };
  interventions: BranchComparison["intervention"][];
  baseline: {
    id: string;
    digestSha256: string;
    kind: BranchBaselineKind;
  } | null;
  result: {
    id: string;
    digestSha256: string;
    kind: BranchBaselineKind;
  } | null;
  path: BranchComparisonPathRow[];
  firstDivergence: {
    rowIndex: number;
    reason: string;
    plannedIntervention: boolean;
  } | null;
  baselineHasError: boolean | null;
  resultHasError: boolean | null;
  canonicalDigest: string | null;
};

export type BranchDiagnosticAssessmentValue =
  "not_evaluated" | "failed" | "inconclusive" | "diagnostic_pass";

export type BranchAssessment = {
  id: string;
  branchId: BranchId;
  value: BranchDiagnosticAssessmentValue;
  source: "human" | "external_validator";
  label: string;
  evidence: {
    schemaVersion: 1;
    attemptId: BranchAttemptId;
    resultSnapshotId: string;
    comparisonDigest: string;
    externalValidator: {
      name: string;
      recordId: string;
      reference: string | null;
      metadata: unknown;
    } | null;
  };
  actor: FailureActor;
  createdAt: string;
};

export type BranchFindingEvidence = {
  schemaVersion: 1;
  baselineSnapshotId: string;
  resultSnapshotId: string;
  comparisonDigest: string;
  assessmentId: string | null;
  boundaryRuleId: string | null;
  baselineSpanId: string | null;
  resultSpanId: string | null;
};

export type BranchFinding = {
  id: string;
  branchId: BranchId;
  body: string;
  evidence: BranchFindingEvidence;
  version: number;
  actor: FailureActor;
  createdAt: string;
  updatedAt: string;
};

export type BranchControlView = {
  graph: BranchGraph;
  activeAttempt: BranchAttempt | null;
  occurrence: BreakpointOccurrence | null;
  decision: BranchDecision | null;
  afterDivergence: boolean;
};

export type ExperimentSessionId = `experiment_${string}`;
export type ExperimentSessionStatus =
  | "draft"
  | "armed"
  | "replaying"
  | "paused"
  | "running_live"
  | "completed"
  | "cancelled"
  | "failed"
  | "promoted"
  | "discarded";

export type ExperimentIntervention = {
  boundaryRuleId: string;
  boundaryKind: BranchBoundaryKind;
  operationKind: BranchOperationKind;
  operationName: string;
  sequenceIndex: number;
  decisionKind: BranchDecisionKind | null;
  provenance: BranchProvenance | null;
  changed: boolean;
};

export type ExperimentSession = {
  id: ExperimentSessionId;
  failureId: FailureId;
  branch: ControlledBranch;
  expectedEffect: string;
  status: ExperimentSessionStatus;
  latestAttempt: BranchAttempt | null;
  interventions: ExperimentIntervention[];
  selectedBreakpointCount: number;
  editedBreakpointCount: number;
  skippedBoundaryRuleIds: string[];
  version: number;
  createdAt: string;
  updatedAt: string;
  promotedAt: string | null;
  discardedAt: string | null;
};

export type ExperimentSessionList = {
  failureId: FailureId;
  sessions: ExperimentSession[];
};

export type ExperimentControlView = {
  session: ExperimentSession;
  occurrence: BreakpointOccurrence | null;
  decision: BranchDecision | null;
};

export type PromoteExperimentSessionResult = {
  session: ExperimentSession;
  branch: ControlledBranch;
};

export type BranchBoundaryCandidate = {
  spanId: string;
  boundaryKind: BranchBoundaryKind;
  operationKind: BranchOperationKind;
  operationName: string;
  operationServer: string | null;
  agentScope: string | null;
  sequenceIndex: number;
  recordedValue: unknown;
  descriptor: Record<string, unknown>;
  preview: string;
};

export type BranchBoundaryPreview = {
  failureId: FailureId;
  parentBranchId: BranchId | null;
  baselineKind: BranchBaselineKind;
  baselineSnapshotId: string;
  baselineDigest: string;
  candidates: BranchBoundaryCandidate[];
};

export type PromoteTraceInput = {
  traceId: string;
  markFailedIfNeeded: boolean;
};
export type PromoteTraceResult = {
  failure: Failure;
  snapshot: FailureEvidenceSnapshotSummary;
  alreadyExisted: boolean;
};

export type FailurePatch = {
  title?: string;
  status?: string;
  ownerLabel?: string | null;
};

export type UpdateFailureInput = {
  failureId: FailureId;
  expectedVersion: number;
  patch: FailurePatch;
};

export type DeleteFailureInput = {
  failureId: FailureId;
  expectedVersion: number;
  confirmDisplayNumber: number;
};

export type CreateFailureNoteInput = { failureId: FailureId; body: string };
export type UpdateFailureNoteInput = {
  failureId: FailureId;
  noteId: string;
  expectedVersion: number;
  body: string;
};
export type CreateFailureHypothesisInput = {
  failureId: FailureId;
  statement: string;
};
export type UpdateFailureHypothesisInput = {
  failureId: FailureId;
  hypothesisId: string;
  expectedVersion: number;
  statement: string;
};
export type CreateFailureExperimentPlanInput = {
  failureId: FailureId;
  description: string;
};
export type UpdateFailureExperimentPlanInput = {
  failureId: FailureId;
  planId: string;
  expectedVersion: number;
  description: string;
};
export type DeleteFailureArtifactInput = {
  failureId: FailureId;
  artifactId: string;
  expectedVersion: number;
};

export type FailureCursor = {
  version: 1;
  lastActivityAt: string;
  id: FailureId;
};

export type ListFailuresInput = {
  statuses?: FailureStatus[];
  ownerLabel?: string | null;
  limit?: number;
  after?: string | null;
};

export type ListFailuresPage = {
  items: FailureSummary[];
  nextCursor: string | null;
};

export type FailureErrorCode =
  | "TRACE_NOT_FOUND"
  | "TRACE_NOT_FAILED"
  | "TRACE_IN_FLIGHT"
  | "EVIDENCE_CORRUPT"
  | "FAILURE_NOT_FOUND"
  | "VERSION_CONFLICT"
  | "INVALID_TRANSITION"
  | "VALIDATION_ERROR"
  | "REPLAY_NOT_AVAILABLE"
  | "REPLAY_ALREADY_ACTIVE"
  | "BRANCH_NOT_FOUND"
  | "INVALID_PARENT"
  | "PARENT_NOT_COMPLETE"
  | "BRANCH_ALREADY_ACTIVE"
  | "INVALID_EDIT"
  | "CONTROL_CONFLICT"
  | "EXECUTION_MISMATCH"
  | "SDK_INCOMPATIBLE"
  | "CONTROL_LOST"
  | "RESULT_SNAPSHOT_FAILED"
  | "OUTCOME_CONTRACT_NOT_FOUND"
  | "ACTUAL_CHANGE_NOT_FOUND"
  | "INVALID_DEFINITION"
  | "STALE_VERIFICATION"
  | "VERIFICATION_CONFLICT"
  | "VALIDATOR_MISMATCH"
  | "NO_OVERRIDE_VIOLATION"
  | "VERIFICATION_CONTROL_LOST"
  | "REGRESSION_NOT_FOUND"
  | "INTERNAL_ERROR";

export type FailureServiceError = {
  code: FailureErrorCode;
  message: string;
  details?: Record<string, unknown>;
};

export type DeleteFailureResult = { deleted: true };

export type MemoryAgent = {
  agentName: string;
  payloadBytes: number;
  payloadCount: number;
  conversationCount: number;
};

export type MemorySummary = {
  /** Uncompressed logical size (SUM of payload index `bytes`). */
  totalPayloadBytes: number;
  totalPayloadCount: number;
  /** Gzipped blob store size on disk (same as header badge). */
  payloadsDiskBytes: number;
  dbBytes: number;
  agents: MemoryAgent[];
};

export type MemoryConversation = {
  traceId: string;
  agentName?: string | null;
  serviceName?: string | null;
  title?: string | null;
  startedAtNs?: number | null;
  hasError: boolean;
  payloadBytes: number;
  payloadCount: number;
};

export type AppIconPreference = "light" | "dark";
export type OnboardingStep =
  | "PRIVACY"
  | "PYTHON_SDK"
  | "MCP"
  | "DIAGNOSTICS"
  | "READY";

export type AppSettings = {
  /** Desktop app icon shown in the macOS Dock. */
  appIcon?: AppIconPreference;
  truncateCharsPerMessage: number;
  /** Master Tool Mocker switch; per-rule enabled flags are preserved when false. */
  mocksEnabled?: boolean;
  /** When false, Replay UI only offers tools_only (Mode A). */
  advancedReplayEnabled?: boolean;
  /** Default-on product analytics; the user can opt out independently. */
  productAnalyticsEnabled: boolean;
  /** Default-on sanitized crash reporting; the user can opt out independently. */
  crashReportingEnabled: boolean;
  /** Latest onboarding contract completed on this installation. */
  onboardingCompletedVersion?: number;
  /** Furthest safe, resumable step in the active onboarding contract. */
  onboardingStep?: OnboardingStep;
  otlpPort?: number;
  mcpPort?: number;
};

export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}
