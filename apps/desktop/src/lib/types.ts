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
}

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

export function parseReplayDiff(raw: string | null | undefined): ReplayDiff | null {
  if (!raw) return null;
  try {
    const v = JSON.parse(raw) as ReplayDiff;
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
};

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
export type FailureStatus = "investigating" | "paused" | "dismissed";
export type FailureActorKind = "desktop_user" | "ide_agent" | "system";
export type EvidenceCompleteness = "complete" | "partial";
export type FailureTraceLinkRole = "source" | "reproduction";
export type OutcomeContractState = "not_defined";

export type FailureActor = {
  kind: FailureActorKind;
  label: string;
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
  | "armed"
  | "running"
  | "completed"
  | "cancelled"
  | "failed";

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
export type CreateFailureHypothesisInput = { failureId: FailureId; statement: string };
export type UpdateFailureHypothesisInput = {
  failureId: FailureId;
  hypothesisId: string;
  expectedVersion: number;
  statement: string;
};
export type CreateFailureExperimentPlanInput = { failureId: FailureId; description: string };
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

export type AppSettings = {
  /** Desktop app icon shown in the macOS Dock. */
  appIcon?: AppIconPreference;
  truncateCharsPerMessage: number;
  /** Master Tool Mocker switch; per-rule enabled flags are preserved when false. */
  mocksEnabled?: boolean;
  /** When false, Replay UI only offers tools_only (Mode A). */
  advancedReplayEnabled?: boolean;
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
