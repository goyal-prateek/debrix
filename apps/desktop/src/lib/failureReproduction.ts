import type {
  FailureReproductionAttempt,
  FailureReproductionStatus,
  ReplaySession,
} from "./types";

export type ReproductionTone = "warning" | "live" | "neutral" | "failed";

export function reproductionStatusTone(
  status: FailureReproductionStatus,
): ReproductionTone {
  if (status === "armed") return "warning";
  if (status === "running") return "live";
  if (status === "failed") return "failed";
  return "neutral";
}

export function reproductionStatusLabel(
  status: FailureReproductionStatus,
): string {
  return status.slice(0, 1).toUpperCase() + status.slice(1);
}

export function isActiveReproduction(
  value: FailureReproductionAttempt | ReplaySession,
): boolean {
  return value.status === "armed" || value.status === "running";
}

export function awaitsResultIngestion(
  attempt: FailureReproductionAttempt,
): boolean {
  return (
    attempt.status === "completed" &&
    attempt.resultTraceId !== null &&
    !attempt.resultTraceAvailable &&
    !attempt.resultWasAvailable
  );
}

export function mergeReproductionAttempts(
  current: FailureReproductionAttempt[],
  incoming: FailureReproductionAttempt[],
): FailureReproductionAttempt[] {
  const byId = new Map(current.map((item) => [item.replaySessionId, item]));
  for (const item of incoming) byId.set(item.replaySessionId, item);
  return Array.from(byId.values()).sort(
    (left, right) =>
      right.createdAt.localeCompare(left.createdAt) ||
      right.replaySessionId.localeCompare(left.replaySessionId),
  );
}
