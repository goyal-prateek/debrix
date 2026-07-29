import type {
  BranchBoundaryKind,
  BranchComparison,
  BranchComparisonStep,
  BranchControlView,
  BranchGraph,
  BranchId,
  BranchWorkspaceNode,
  ControlledBranch,
} from "./types";

const failureId = "failure_01arz3ndektsv4rrffq69g5fav" as const;
const originalSnapshotId = "failure_snapshot_fixture_original";

function branch(
  id: BranchId,
  title: string,
  parentBranchId: BranchId | null,
  depth: number,
  sequence: number,
  boundaryKind: BranchBoundaryKind = "result",
): ControlledBranch {
  const recordedValue = {
    input: { query: "Paris", limit: 3 },
    result: { kind: "result", value: { destinations: [] } },
    error: {
      kind: "error",
      error: { kind: "TimeoutError", message: "Recorded timeout" },
    },
    messages: {
      messages: [
        {
          role: "developer",
          content: "Use the approved destination tools.",
          metadata: { priority: 2 },
        },
        {
          role: "assistant",
          content: "",
          tool_calls: [
            {
              id: "call_1",
              function: {
                name: "lookup_destination",
                arguments: { query: "Paris", limit: 3 },
              },
            },
          ],
        },
      ],
    },
    model_output: {
      kind: "result",
      value: {
        content: "Paris is the recorded recommendation.",
        model: "provider-model",
        usage: { input_tokens: 42, output_tokens: 18 },
        metadata: { finish_reason: "stop" },
      },
    },
  }[boundaryKind];
  const descriptor = {
    input: {
      schemaVersion: 1,
      operationKind: "tool",
      jsonKind: "object",
      parameters: [
        {
          name: "query",
          kind: "positional_or_keyword",
          required: true,
          hasDefault: false,
          editable: true,
          jsonKind: "string",
          pythonType: "builtins.str",
        },
        {
          name: "limit",
          kind: "keyword_only",
          required: false,
          hasDefault: true,
          editable: true,
          jsonKind: "number",
          pythonType: "builtins.int",
        },
      ],
    },
    result: {
      schemaVersion: 1,
      envelopeKind: "result",
      jsonKind: "object",
      allowKindChange: false,
    },
    error: {
      schemaVersion: 1,
      envelopeKind: "error",
      jsonKind: "object",
      allowKindChange: false,
    },
    messages: {
      schemaVersion: 1,
      operationKind: "llm",
      jsonKind: "object",
      parameters: [
        {
          name: "messages",
          kind: "sequence",
          required: true,
          hasDefault: false,
          editable: true,
          jsonKind: "array",
          pythonType: "builtins.list",
        },
      ],
    },
    model_output: {
      schemaVersion: 1,
      envelopeKind: "result",
      jsonKind: "object",
      shapePolicy: "recorded_recursive",
    },
  }[boundaryKind];
  const llmBoundary =
    boundaryKind === "messages" || boundaryKind === "model_output";
  return {
    id,
    failureId,
    parentBranchId,
    depth,
    baselineKind: parentBranchId ? "branch_result" : "original",
    baselineSnapshotId: parentBranchId
      ? `branch_snapshot_${parentBranchId}`
      : originalSnapshotId,
    baselineDigest: "a".repeat(64),
    title,
    hypothesis: `Changing ${title.toLowerCase()} should narrow the failing path.`,
    changeSummary:
      boundaryKind === "input"
        ? "Selected operation arguments"
        : boundaryKind === "messages"
          ? "Selected provider messages"
          : boundaryKind === "model_output"
            ? "Selected model output"
            : "Selected result envelope",
    constants: { model: "recorded", temperature: 0 },
    interventionMode: "controlled",
    interventionCount: 1,
    skippedBoundaryCount: 0,
    version: 1,
    createdAt: `2026-07-26T00:00:0${sequence}.000Z`,
    updatedAt: `2026-07-26T00:00:0${sequence}.000Z`,
    boundaryRules: [
      {
        id: `boundary_rule_fixture_${sequence}`,
        ordinal: 0,
        role: "selected",
        boundaryKind,
        operationKind: llmBoundary ? "llm" : "tool",
        operationName: llmBoundary ? "complete" : "lookup_destination",
        operationServer: null,
        agentScope: "planner",
        sequenceIndex: 0,
        baselineSpanId: `000000000000000${sequence}`,
        baselineEventId: null,
        recordedValue,
        descriptor,
        recordedDigest: "b".repeat(64),
      },
    ],
  };
}

export const BRANCH_DRAFT_FIXTURE = branch(
  "branch_01arz3ndektsv4rrffq69g5faa",
  "Return one destination",
  null,
  1,
  1,
);
const siblingB = branch(
  "branch_01arz3ndektsv4rrffq69g5fab",
  "Return ranked destinations",
  null,
  1,
  2,
);
export const BRANCH_LLM_FIXTURE = branch(
  "branch_01arz3ndektsv4rrffq69g5fac",
  "Adjust ranking arguments",
  siblingB.id,
  2,
  3,
  "messages",
);

export const BRANCH_GRAPH_FIXTURE: BranchGraph = {
  failureId,
  originalSnapshotId,
  originalSnapshotDigest: "c".repeat(64),
  nodes: [
    {
      branch: BRANCH_DRAFT_FIXTURE,
      latestAttempt: {
        id: "branch_attempt_01arz3ndektsv4rrffq69g5faa",
        attemptNumber: 1,
        status: "completed",
        boundTraceId: "1".repeat(32),
        resultTraceId: "1".repeat(32),
        resultSnapshotId: "branch_snapshot_fixture_a",
        updatedAt: "2026-07-26T00:01:00.000Z",
      },
      latestProvenance: "edited",
      latestOccurrenceState: "delivered",
      latestAssessment: null,
      findingCount: 0,
      compareToParentSnapshotId: originalSnapshotId,
      compareToOriginalSnapshotId: originalSnapshotId,
    },
    {
      branch: siblingB,
      latestAttempt: {
        id: "branch_attempt_01arz3ndektsv4rrffq69g5fab",
        attemptNumber: 1,
        status: "completed",
        boundTraceId: "2".repeat(32),
        resultTraceId: "2".repeat(32),
        resultSnapshotId: "branch_snapshot_fixture_b",
        updatedAt: "2026-07-26T00:02:00.000Z",
      },
      latestProvenance: "recorded",
      latestOccurrenceState: "delivered",
      latestAssessment: null,
      findingCount: 0,
      compareToParentSnapshotId: originalSnapshotId,
      compareToOriginalSnapshotId: originalSnapshotId,
    },
    {
      branch: BRANCH_LLM_FIXTURE,
      latestAttempt: {
        id: "branch_attempt_01arz3ndektsv4rrffq69g5fac",
        attemptNumber: 1,
        status: "waiting",
        boundTraceId: "3".repeat(32),
        resultTraceId: null,
        resultSnapshotId: null,
        updatedAt: "2026-07-26T00:03:00.000Z",
      },
      latestProvenance: null,
      latestOccurrenceState: "waiting",
      latestAssessment: null,
      findingCount: 0,
      compareToParentSnapshotId: "branch_snapshot_fixture_b",
      compareToOriginalSnapshotId: originalSnapshotId,
    },
  ],
};

export const BRANCH_WAITING_FIXTURE: BranchControlView = {
  graph: BRANCH_GRAPH_FIXTURE,
  afterDivergence: false,
  activeAttempt: {
    id: "branch_attempt_01arz3ndektsv4rrffq69g5fac",
    branchId: BRANCH_LLM_FIXTURE.id,
    attemptNumber: 1,
    status: "waiting",
    protocolVersion: 1,
    prefixCursor: 0,
    boundTraceId: "3".repeat(32),
    heartbeatAt: "2026-07-26T00:03:00.000Z",
    resultTraceId: null,
    resultSnapshotId: null,
    resultSnapshotDigest: null,
    failureCode: null,
    failureMessage: null,
    version: 2,
    createdAt: "2026-07-26T00:03:00.000Z",
    startedAt: "2026-07-26T00:03:00.000Z",
    updatedAt: "2026-07-26T00:03:00.000Z",
    completedAt: null,
  },
  occurrence: {
    id: "occurrence_01arz3ndektsv4rrffq69g5fac",
    attemptId: "branch_attempt_01arz3ndektsv4rrffq69g5fac",
    boundaryRuleId: BRANCH_LLM_FIXTURE.boundaryRules[0].id,
    requestId: "request_fixture_waiting",
    requestHash: "d".repeat(64),
    runtimeSpanId: "0000000000000003",
    parentRuntimeSpanId: null,
    sequenceIndex: 0,
    state: "waiting",
    recordedValue: BRANCH_LLM_FIXTURE.boundaryRules[0].recordedValue,
    currentValue: BRANCH_LLM_FIXTURE.boundaryRules[0].recordedValue,
    descriptor: BRANCH_LLM_FIXTURE.boundaryRules[0].descriptor,
    validationErrors: [],
    registeredAt: "2026-07-26T00:03:00.000Z",
    waitingAt: "2026-07-26T00:03:00.000Z",
    decidedAt: null,
    deliveredAt: null,
  },
  decision: null,
};

const llmInspectorAttempt = {
  ...BRANCH_WAITING_FIXTURE.activeAttempt!,
  status: "completed" as const,
  prefixCursor: 1,
  resultTraceId: "4".repeat(32),
  resultSnapshotId: "branch_snapshot_fixture_llm",
  resultSnapshotDigest: "e".repeat(64),
  heartbeatAt: null,
  version: 4,
  completedAt: "2026-07-26T00:04:00.000Z",
};
const llmInspectorOccurrence = {
  ...BRANCH_WAITING_FIXTURE.occurrence!,
  state: "delivered" as const,
  decidedAt: "2026-07-26T00:03:30.000Z",
  deliveredAt: "2026-07-26T00:03:31.000Z",
};

export const BRANCH_INSPECTOR_GRAPH_FIXTURE: BranchGraph = {
  ...BRANCH_GRAPH_FIXTURE,
  nodes: BRANCH_GRAPH_FIXTURE.nodes.map((node) =>
    node.branch.id === BRANCH_LLM_FIXTURE.id
      ? {
          ...node,
          latestAttempt: {
            id: llmInspectorAttempt.id,
            attemptNumber: llmInspectorAttempt.attemptNumber,
            status: llmInspectorAttempt.status,
            boundTraceId: llmInspectorAttempt.boundTraceId,
            resultTraceId: llmInspectorAttempt.resultTraceId,
            resultSnapshotId: llmInspectorAttempt.resultSnapshotId,
            updatedAt: llmInspectorAttempt.updatedAt,
          },
          latestProvenance: "edited" as const,
          latestOccurrenceState: "delivered" as const,
          latestAssessment: null,
          findingCount: 1,
        }
      : node,
  ),
};

export const BRANCH_INSPECTOR_WORKSPACE_FIXTURE: BranchWorkspaceNode = {
  branch: BRANCH_LLM_FIXTURE,
  assessments: [
    {
      id: "branch_assessment_01arz3ndektsv4rrffq69g5fac",
      branchId: BRANCH_LLM_FIXTURE.id,
      value: "inconclusive",
      source: "human",
      label: "The captured error disappeared; downstream quality is unverified.",
      evidence: {
        schemaVersion: 1,
        attemptId: llmInspectorAttempt.id,
        resultSnapshotId: llmInspectorAttempt.resultSnapshotId!,
        comparisonDigest: "9".repeat(64),
        externalValidator: null,
      },
      actor: { kind: "desktop_user", label: "Desktop user" },
      createdAt: "2026-07-26T00:05:00.000Z",
    },
  ],
  findings: [
    {
      id: "branch_finding_01arz3ndektsv4rrffq69g5fac",
      branchId: BRANCH_LLM_FIXTURE.id,
      body: "The edited provider messages preserve the lookup, then remove the recorded fallback error.",
      evidence: {
        schemaVersion: 1,
        baselineSnapshotId: "branch_snapshot_fixture_b",
        resultSnapshotId: llmInspectorAttempt.resultSnapshotId!,
        comparisonDigest: "9".repeat(64),
        assessmentId: "branch_assessment_01arz3ndektsv4rrffq69g5fac",
        boundaryRuleId: BRANCH_LLM_FIXTURE.boundaryRules[0].id,
        baselineSpanId: "span_lookup_baseline",
        resultSpanId: "span_lookup_result",
      },
      version: 1,
      actor: { kind: "desktop_user", label: "Desktop user" },
      createdAt: "2026-07-26T00:06:00.000Z",
      updatedAt: "2026-07-26T00:06:00.000Z",
    },
  ],
  attempts: [
    {
      attempt: llmInspectorAttempt,
      occurrences: [
        {
          occurrence: llmInspectorOccurrence,
          decision: {
            id: "decision_fixture_llm",
            occurrenceId: llmInspectorOccurrence.id,
            kind: "invoke",
            provenance: "edited",
            payload: {
              messages: [
                {
                  role: "developer",
                  content: "Use only the approved destination tools.",
                  metadata: { priority: 3 },
                },
                {
                  role: "assistant",
                  content: "Calling the destination lookup.",
                  tool_calls: [
                    {
                      id: "call_2",
                      function: {
                        name: "lookup_destination",
                        arguments: { query: "Paris", limit: 4 },
                      },
                    },
                  ],
                },
              ],
            },
            payloadDigest: "f".repeat(64),
            actor: { kind: "desktop_user", label: "Desktop user" },
            createdAt: "2026-07-26T00:03:30.000Z",
          },
        },
      ],
    },
  ],
};

const baselineStep: BranchComparisonStep = {
  semanticKey: '[1,"tool","lookup_destination",null,"svc",["planner"]]#1',
  debrixKind: "tool",
  name: "lookup_destination",
  server: null,
  serviceName: "svc",
  agentPath: ["planner"],
  occurrence: 1,
  statusCode: 2,
  statusMessage: "Recorded fallback failed",
  provenance: "recorded",
  output: {
    jsonKind: "object",
    preview: '{"error":"FallbackUnavailable"}',
    digestSha256: "7".repeat(64),
    bytes: 31,
  },
  spanId: "span_lookup_baseline",
};

const branchComparisonIntervention: BranchComparison["intervention"] = {
  boundaryRuleId: BRANCH_LLM_FIXTURE.boundaryRules[0].id,
  boundaryKind: "messages",
  operationKind: "llm",
  operationName: BRANCH_LLM_FIXTURE.boundaryRules[0].operationName,
  sequenceIndex: 3,
  recordedValue: BRANCH_LLM_FIXTURE.boundaryRules[0].recordedValue,
  resolvedValue:
    BRANCH_INSPECTOR_WORKSPACE_FIXTURE.attempts[0].occurrences[0].decision
      ?.payload ?? null,
  decisionKind: "invoke",
  provenance: "edited",
  frozenRuleCount: 3,
  frozenRules: [
    {
      boundaryRuleId: "boundary_rule_fixture_frozen",
      boundaryKind: "result",
      operationKind: "tool",
      operationName: "resolve_profile",
      sequenceIndex: 2,
      recordedDigest: "6".repeat(64),
    },
  ],
  constants: { downstream: "live" },
};

export const BRANCH_COMPARISON_FIXTURE: BranchComparison = {
  schema: "debrix.branch-comparison.v1",
  schemaVersion: 1,
  availability: "ready",
  unavailableReason: null,
  failureId,
  branchId: BRANCH_LLM_FIXTURE.id,
  target: "parent",
  hypothesis: BRANCH_LLM_FIXTURE.hypothesis,
  changeSummary: BRANCH_LLM_FIXTURE.changeSummary,
  interventionMode: "controlled",
  interventionCount: 1,
  skippedBoundaryCount: 0,
  intervention: branchComparisonIntervention,
  interventions: [branchComparisonIntervention],
  baseline: {
    id: "branch_snapshot_fixture_b",
    digestSha256: "b".repeat(64),
    kind: "branch_result",
  },
  result: {
    id: llmInspectorAttempt.resultSnapshotId!,
    digestSha256: llmInspectorAttempt.resultSnapshotDigest!,
    kind: "branch_result",
  },
  path: [
    {
      change: "unchanged",
      baselineIndex: 0,
      resultIndex: 0,
      baseline: {
        ...baselineStep,
        semanticKey: '[1,"agent","planner",null,"svc",["planner"]]#1',
        debrixKind: "agent",
        name: "planner",
        statusCode: 1,
        statusMessage: null,
        output: null,
        spanId: "span_agent_baseline",
      },
      result: {
        ...baselineStep,
        semanticKey: '[1,"agent","planner",null,"svc",["planner"]]#1',
        debrixKind: "agent",
        name: "planner",
        statusCode: 1,
        statusMessage: null,
        output: null,
        spanId: "span_agent_result",
      },
    },
    {
      change: "changed",
      baselineIndex: 1,
      resultIndex: 1,
      baseline: baselineStep,
      result: {
        ...baselineStep,
        statusCode: 1,
        statusMessage: null,
        provenance: "live",
        output: {
          jsonKind: "object",
          preview: '{"destinations":["Paris","Lyon"]}',
          digestSha256: "8".repeat(64),
          bytes: 33,
        },
        spanId: "span_lookup_result",
      },
    },
    {
      change: "added",
      baselineIndex: null,
      resultIndex: 2,
      baseline: null,
      result: {
        ...baselineStep,
        semanticKey: '[1,"tool","rank_destination",null,"svc",["planner"]]#1',
        name: "rank_destination",
        statusCode: 1,
        statusMessage: null,
        provenance: "live",
        output: {
          jsonKind: "object",
          preview: '{"winner":"Paris"}',
          digestSha256: "a".repeat(64),
          bytes: 18,
        },
        spanId: "span_rank_result",
      },
    },
  ],
  firstDivergence: {
    rowIndex: 1,
    reason: "The first aligned operation has a different outcome.",
    plannedIntervention: true,
  },
  baselineHasError: true,
  resultHasError: false,
  canonicalDigest: "9".repeat(64),
};

export const BRANCH_PREVIEW_FIXTURE = {
  failureId,
  parentBranchId: null,
  baselineKind: "original" as const,
  baselineSnapshotId: originalSnapshotId,
  baselineDigest: "c".repeat(64),
  candidates: [
    {
      spanId: "0000000000000001",
      boundaryKind: "input" as const,
      operationKind: "tool" as const,
      operationName: "lookup_destination",
      operationServer: null,
      agentScope: "planner",
      sequenceIndex: 0,
      recordedValue: { query: "Paris", limit: 3 },
      descriptor: {
        schemaVersion: 1,
        operationKind: "tool",
        jsonKind: "object",
        parameters: [
          {
            name: "query",
            kind: "positional_or_keyword",
            required: true,
            hasDefault: false,
            editable: true,
            jsonKind: "string",
            pythonType: "builtins.str",
          },
          {
            name: "limit",
            kind: "keyword_only",
            required: false,
            hasDefault: true,
            editable: true,
            jsonKind: "number",
            pythonType: "builtins.int",
          },
        ],
      },
      preview: "{\"query\":\"Paris\",\"limit\":3}",
    },
    {
      spanId: "0000000000000001",
      boundaryKind: "result" as const,
      operationKind: "tool" as const,
      operationName: "lookup_destination",
      operationServer: null,
      agentScope: "planner",
      sequenceIndex: 0,
      recordedValue: { kind: "result", value: { destinations: [] } },
      descriptor: {
        schemaVersion: 1,
        envelopeKind: "result",
        jsonKind: "object",
        allowKindChange: false,
      },
      preview: "{\"destinations\":[]}",
    },
    {
      spanId: "0000000000000002",
      boundaryKind: "messages" as const,
      operationKind: "llm" as const,
      operationName: "complete",
      operationServer: null,
      agentScope: "planner",
      sequenceIndex: 1,
      recordedValue: {
        messages: [
          {
            role: "developer",
            content: "Use the approved destination tools.",
            metadata: { priority: 2 },
          },
          {
            role: "user",
            content: "Recommend a destination.",
          },
        ],
      },
      descriptor: {
        schemaVersion: 1,
        operationKind: "llm",
        jsonKind: "object",
        parameters: [
          {
            name: "messages",
            kind: "sequence",
            required: true,
            hasDefault: false,
            editable: true,
            jsonKind: "array",
            pythonType: "builtins.list",
          },
        ],
      },
      preview: "2 messages · developer, user",
    },
    {
      spanId: "0000000000000002",
      boundaryKind: "model_output" as const,
      operationKind: "llm" as const,
      operationName: "complete",
      operationServer: null,
      agentScope: "planner",
      sequenceIndex: 1,
      recordedValue: {
        kind: "result",
        value: {
          content: "Paris is the recorded recommendation.",
          model: "provider-model",
          usage: { input_tokens: 42, output_tokens: 18 },
          metadata: { finish_reason: "stop" },
        },
      },
      descriptor: {
        schemaVersion: 1,
        envelopeKind: "result",
        jsonKind: "object",
        shapePolicy: "recorded_recursive",
      },
      preview: "Paris is the recorded recommendation.",
    },
  ],
};
