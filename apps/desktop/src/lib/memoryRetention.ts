export type MemoryPendingAction =
  | { kind: "truncate-agent"; agentName: string }
  | { kind: "delete-agent"; agentName: string }
  | { kind: "truncate-conversation"; traceId: string }
  | {
      kind: "delete-conversation";
      traceId: string;
      deleteTrace: boolean;
    };

export type MemoryRetentionConfirmation = {
  title: string;
  body: string;
  confirm: string;
  danger: boolean;
  toggleTrace: boolean;
};

const PRESERVED_FAILURE_COPY =
  "Existing promoted Failure snapshots and pinned evidence remain preserved.";

export const DELETE_EVERYTHING_CONFIRMATION =
  "Permanently removes all Failures, notebooks, activity, reproduction history, traces, and conversation payloads from this machine. Connection and mock settings are kept. This cannot be undone.";

export function memoryRetentionConfirmation(
  pending: MemoryPendingAction,
): MemoryRetentionConfirmation {
  if (pending.kind === "truncate-agent") {
    return {
      title: `Truncate agent “${pending.agentName}”?`,
      body: `Shortens only this agent’s mutable payloads and marks them [TRUNCATED by Debrix]. ${PRESERVED_FAILURE_COPY} Trace-based replay or inspection may be incomplete afterward.`,
      confirm: "Truncate",
      danger: false,
      toggleTrace: false,
    };
  }
  if (pending.kind === "delete-agent") {
    return {
      title: `Delete agent “${pending.agentName}”?`,
      body: `Removes mutable payloads and traces for this agent. ${PRESERVED_FAILURE_COPY} This cannot be undone.`,
      confirm: "Delete",
      danger: true,
      toggleTrace: false,
    };
  }
  if (pending.kind === "truncate-conversation") {
    return {
      title: "Truncate conversation?",
      body: `Shortens this conversation’s mutable message contents and marks them [TRUNCATED by Debrix]. ${PRESERVED_FAILURE_COPY}`,
      confirm: "Truncate",
      danger: false,
      toggleTrace: false,
    };
  }
  return {
    title: "Delete conversation payloads?",
    body: pending.deleteTrace
      ? `Removes the mutable payloads and trace skeleton (spans). ${PRESERVED_FAILURE_COPY}`
      : `Removes the mutable payloads while keeping the span tree. ${PRESERVED_FAILURE_COPY}`,
    confirm: "Delete",
    danger: true,
    toggleTrace: true,
  };
}
