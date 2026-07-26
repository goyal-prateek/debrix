import type {
  Failure,
  FailureActivityRevision,
  FailureDetail,
  FailureExperimentPlan,
  FailureHypothesis,
  FailureMutationResult,
  FailureNote,
  FailureStatus,
} from "./types";

type StableArtifact = { id: string; createdAt: string };
type NotebookValue =
  Failure | FailureNote | FailureHypothesis | FailureExperimentPlan;
export type NotebookResource =
  "failure" | "notes" | "hypotheses" | "experimentPlans";

export type ArtifactDraftSaveTrigger = "autosave" | "blur" | "finish" | "flush";

export function shouldCloseArtifactDraftAfterSave(input: {
  trigger: ArtifactDraftSaveTrigger;
  hasPersistedArtifact: boolean;
  hasText: boolean;
}): boolean {
  return (
    input.trigger === "finish" ||
    (input.trigger === "blur" && !input.hasPersistedArtifact && !input.hasText)
  );
}

export type SerializedAutosaveQueue = {
  enqueue<T>(task: () => Promise<T>): Promise<T>;
};

export function createSerializedAutosaveQueue(): SerializedAutosaveQueue {
  let tail: Promise<unknown> = Promise.resolve();
  return {
    enqueue<T>(task: () => Promise<T>): Promise<T> {
      const next = tail.then(task, task);
      tail = next.then(
        () => undefined,
        () => undefined,
      );
      return next;
    },
  };
}

export function sortArtifactsNewestFirst<T extends StableArtifact>(
  values: readonly T[],
): T[] {
  return [...values].sort(
    (left, right) =>
      right.createdAt.localeCompare(left.createdAt) ||
      right.id.localeCompare(left.id),
  );
}

export function allowedFailureStatuses(
  current: FailureStatus,
): FailureStatus[] {
  if (current === "investigating") {
    return ["investigating", "paused", "dismissed"];
  }
  if (current === "paused") {
    return ["paused", "investigating", "dismissed"];
  }
  if (current === "dismissed") {
    return ["dismissed", "investigating"];
  }
  return ["fixed", "investigating"];
}

export function activitySummary(activity: FailureActivityRevision): string {
  switch (activity.eventKind) {
    case "failure_created":
      return "Created the Failure";
    case "failure_updated":
      return "Updated investigation details";
    case "note_created":
      return "Added a note";
    case "note_updated":
      return "Edited a note";
    case "note_deleted":
      return "Deleted a note";
    case "hypothesis_created":
      return "Added a hypothesis";
    case "hypothesis_updated":
      return "Edited a hypothesis";
    case "hypothesis_deleted":
      return "Deleted a hypothesis";
    case "experiment_plan_created":
      return "Added an experiment plan";
    case "experiment_plan_updated":
      return "Edited an experiment plan";
    case "experiment_plan_deleted":
      return "Deleted an experiment plan";
    case "reproduction_armed":
      return "Armed a reproduction";
    case "reproduction_running":
      return "Started consuming the reproduction tape";
    case "reproduction_completed":
      return "Completed the reproduction tape";
    case "reproduction_cancelled":
      return "Cancelled a reproduction";
    case "reproduction_failed":
      return "Replay engine failed the reproduction";
    default:
      return `Updated ${activity.subjectType.replace(/_/g, " ")}`;
  }
}

function mergeById<T extends { id: string }>(values: T[], value: T): T[] {
  const found = values.some((item) => item.id === value.id);
  return found
    ? values.map((item) => (item.id === value.id ? value : item))
    : [...values, value];
}

export function mergeNotebookMutation<T extends NotebookValue>(
  detail: FailureDetail,
  resource: NotebookResource,
  result: FailureMutationResult<T>,
): { kind: "merged"; detail: FailureDetail } | { kind: "reload" } {
  const currentSequence = detail.activity.reduce(
    (highest, item) => Math.max(highest, item.sequence),
    0,
  );
  if (result.activity && result.activity.sequence !== currentSequence + 1) {
    return { kind: "reload" };
  }

  let next: FailureDetail = detail;
  if (resource === "failure") {
    next = { ...next, failure: result.value as Failure };
  } else if (resource === "notes") {
    next = {
      ...next,
      notes: mergeById(next.notes, result.value as FailureNote),
    };
  } else if (resource === "hypotheses") {
    next = {
      ...next,
      hypotheses: mergeById(next.hypotheses, result.value as FailureHypothesis),
    };
  } else {
    next = {
      ...next,
      experimentPlans: mergeById(
        next.experimentPlans,
        result.value as FailureExperimentPlan,
      ),
    };
  }

  if (result.activity) {
    next = {
      ...next,
      failure:
        resource === "failure"
          ? (result.value as Failure)
          : {
              ...next.failure,
              lastActivityAt: result.activity.occurredAt,
            },
      activity: [result.activity, ...next.activity],
    };
  }
  return { kind: "merged", detail: next };
}

export function removeNotebookArtifact(
  detail: FailureDetail,
  resource: Exclude<NotebookResource, "failure">,
  id: string,
  activity: FailureActivityRevision,
): FailureDetail | null {
  const currentSequence = detail.activity.reduce(
    (highest, item) => Math.max(highest, item.sequence),
    0,
  );
  if (activity.sequence !== currentSequence + 1) return null;
  return {
    ...detail,
    failure: { ...detail.failure, lastActivityAt: activity.occurredAt },
    [resource]: detail[resource].filter((item) => item.id !== id),
    activity: [activity, ...detail.activity],
  };
}
