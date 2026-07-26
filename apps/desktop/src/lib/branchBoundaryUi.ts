import type {
  BranchBoundaryKind,
  BranchProvenance,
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

export function boundaryLiveLabel(kind: BranchBoundaryKind): string {
  if (kind === "messages") return "Model output Live";
  return "Downstream Live";
}

export type EditableMessage = {
  role: string;
  fields: Record<string, unknown>;
};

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
