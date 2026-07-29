import type {
  BranchBoundaryKind,
  BranchBoundaryRule,
  BranchOperationKind,
  BranchProvenance,
  FailureEvidenceSpan,
} from "./types";

export function boundaryMoment(kind: BranchBoundaryKind): string {
  return {
    input: "Before invocation",
    result: "Before return",
    error: "Before return",
    messages: "Before provider call",
    model_output: "Before assistant return",
  }[kind];
}

export function boundaryAction(
  kind: BranchBoundaryKind,
  provenance: Exclude<BranchProvenance, "live">,
): string {
  const source = provenance === "recorded" ? "recorded" : "edited";
  return {
    input: `Invoke ${source} input`,
    result:
      provenance === "recorded"
        ? "Continue with recorded"
        : "Continue with edit",
    error:
      provenance === "recorded"
        ? "Continue with recorded"
        : "Continue with edit",
    messages: `Call provider with ${source} messages`,
    model_output: `Return ${source} output`,
  }[kind];
}

export function boundaryRecordedLabel(kind: BranchBoundaryKind): string {
  return {
    input: "Baseline input",
    result: "Baseline result",
    error: "Baseline error",
    messages: "Recorded messages",
    model_output: "Recorded model output",
  }[kind];
}

export function boundaryProvenanceLabel(
  kind: BranchBoundaryKind,
  provenance: BranchProvenance,
): string {
  const label = `${provenance[0].toUpperCase()}${provenance.slice(1)}`;
  if (kind === "messages") return `Messages ${label}`;
  if (kind === "model_output") return `Model output ${label}`;
  if (kind === "input") return `Input ${label}`;
  return label;
}

export function provenanceBadgeLabel(
  provenance: BranchProvenance,
): string {
  return `${provenance[0].toUpperCase()}${provenance.slice(1)}`;
}

export function boundarySubjectLabel(kind: BranchBoundaryKind): string {
  return {
    input: "Input",
    result: "Result",
    error: "Error",
    messages: "Provider messages",
    model_output: "Model output",
  }[kind];
}

export function boundaryLiveLabel(kind: BranchBoundaryKind): string {
  if (kind === "messages") return "Model output Live";
  return "Downstream Live";
}

export type EditableMessage = {
  role: string;
  fields: Record<string, unknown>;
};

export type ExecutionTimelineStep = {
  spanId: string;
  sequenceIndex: number;
  operationName: string;
  operationKind: BranchOperationKind;
  agentScope: string | null;
  isBreakpoint: boolean;
  boundaryKind: BranchBoundaryKind | null;
};

function spanAttribute(
  span: FailureEvidenceSpan,
  key: string,
): string | null {
  return span.attributes.find((attribute) => attribute.key === key)?.value ?? null;
}

export function executionTimeline(
  spans: FailureEvidenceSpan[],
  rules: BranchBoundaryRule[],
): ExecutionTimelineStep[] {
  const spansById = new Map(spans.map((span) => [span.spanId, span]));
  const agentScope = (span: FailureEvidenceSpan): string | null => {
    let parentId = span.parentSpanId;
    while (parentId) {
      const parent = spansById.get(parentId);
      if (!parent) return null;
      if (parent.debrixKind === "agent") {
        return spanAttribute(parent, "debrix.agent.name") ?? parent.name;
      }
      parentId = parent.parentSpanId;
    }
    return null;
  };

  return spans
    .filter(
      (span) =>
        span.debrixKind === "llm" ||
        span.debrixKind === "tool" ||
        span.debrixKind === "mcp",
    )
    .flatMap((span) => {
      const rawSequence = spanAttribute(
        span,
        "debrix.replay.sequence_index",
      );
      const sequenceIndex = rawSequence === null ? NaN : Number(rawSequence);
      if (!Number.isInteger(sequenceIndex) || sequenceIndex < 0) return [];
      const operationKind = span.debrixKind as BranchOperationKind;
      const scope = agentScope(span);
      const breakpoint =
        rules.find(
          (rule) =>
            rule.role === "selected" &&
            rule.sequenceIndex === sequenceIndex &&
            rule.operationKind === operationKind &&
            rule.operationName === span.name &&
            rule.agentScope === scope,
        ) ?? null;
      return [
        {
          spanId: span.spanId,
          sequenceIndex,
          operationName: span.name,
          operationKind,
          agentScope: scope,
          isBreakpoint: breakpoint !== null,
          boundaryKind: breakpoint?.boundaryKind ?? null,
        },
      ];
    })
    .sort(
      (left, right) =>
        left.sequenceIndex - right.sequenceIndex ||
        left.spanId.localeCompare(right.spanId),
    );
}

export function editableMessages(value: unknown): EditableMessage[] | null {
  if (
    typeof value !== "object" ||
    value === null ||
    !("messages" in value) ||
    !Array.isArray(value.messages)
  ) {
    return null;
  }
  const messages: EditableMessage[] = [];
  for (const item of value.messages) {
    if (
      typeof item !== "object" ||
      item === null ||
      Array.isArray(item) ||
      typeof item.role !== "string" ||
      !item.role.trim()
    ) {
      return null;
    }
    const { role, ...fields } = item as Record<string, unknown> & {
      role: string;
    };
    messages.push({ role, fields });
  }
  return messages;
}

export function messageSummary(value: unknown): string | null {
  const messages = editableMessages(value);
  if (!messages) return null;
  const roles = [...new Set(messages.map((message) => message.role))];
  const count = `${messages.length} ${messages.length === 1 ? "message" : "messages"}`;
  return roles.length ? `${count} · ${roles.join(", ")}` : count;
}
