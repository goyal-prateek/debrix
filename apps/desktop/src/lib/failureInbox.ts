import type {
  FailureDetail,
  FailureStatus,
  FailureSummary,
  ListFailuresInput,
} from "./types";

export type FailureStatusFilter =
  | "active"
  | "investigating"
  | "paused"
  | "dismissed"
  | "fixed"
  | "all";

export type FailureOwnerFilter =
  { kind: "all" } | { kind: "unassigned" } | { kind: "exact"; label: string };

export type FailureInboxFilters = {
  status: FailureStatusFilter;
  owner: FailureOwnerFilter;
};

export const DEFAULT_FAILURE_FILTERS: FailureInboxFilters = {
  status: "active",
  owner: { kind: "all" },
};

export type FailureListLoadReason = "filters" | "refresh" | "focus" | "retry";

export function shouldUseFailureListSkeletonForRequest(input: {
  reason: FailureListLoadReason;
  listHasSettled: boolean;
  hasVisibleContent: boolean;
}): boolean {
  return (
    input.reason === "filters" ||
    !input.listHasSettled ||
    (input.reason === "retry" && !input.hasVisibleContent)
  );
}

export function shouldShowFailureListSkeleton(input: {
  initialLoading: boolean;
  itemCount: number;
  hasPinned: boolean;
}): boolean {
  return input.initialLoading && input.itemCount === 0 && !input.hasPinned;
}

export function statusesForFilter(
  status: FailureStatusFilter,
): FailureStatus[] {
  switch (status) {
    case "active":
      return ["investigating", "paused"];
    case "all":
      return [];
    default:
      return [status];
  }
}

export function listInputForFilters(
  filters: FailureInboxFilters,
  after?: string | null,
): ListFailuresInput {
  const input: ListFailuresInput = {
    statuses: statusesForFilter(filters.status),
    limit: 50,
  };
  if (filters.owner.kind === "unassigned") {
    input.ownerLabel = null;
  } else if (filters.owner.kind === "exact") {
    input.ownerLabel = filters.owner.label.trim();
  }
  if (after) input.after = after;
  return input;
}

export function failureMatchesFilters(
  failure: FailureSummary,
  filters: FailureInboxFilters,
): boolean {
  const statuses = statusesForFilter(filters.status);
  if (statuses.length > 0 && !statuses.includes(failure.status)) return false;
  switch (filters.owner.kind) {
    case "all":
      return true;
    case "unassigned":
      return failure.ownerLabel === null;
    case "exact":
      return failure.ownerLabel === filters.owner.label.trim();
  }
}

export function expandFiltersForFailure(
  filters: FailureInboxFilters,
  failure: FailureSummary,
): FailureInboxFilters {
  const currentStatuses = statusesForFilter(filters.status);
  const nextStatus = currentStatuses.includes(failure.status)
    ? filters.status
    : (filters.status === "investigating" && failure.status === "paused") ||
        (filters.status === "paused" && failure.status === "investigating")
      ? "active"
      : "all";
  let nextOwner = filters.owner;
  if (!failureMatchesOwner(failure, filters.owner)) {
    nextOwner = { kind: "all" };
  }
  return { status: nextStatus, owner: nextOwner };
}

function failureMatchesOwner(
  failure: FailureSummary,
  owner: FailureOwnerFilter,
): boolean {
  switch (owner.kind) {
    case "all":
      return true;
    case "unassigned":
      return failure.ownerLabel === null;
    case "exact":
      return failure.ownerLabel === owner.label.trim();
  }
}

export function selectedSummaryFromDetail(
  detail: FailureDetail,
): FailureSummary {
  return {
    ...detail.failure,
    sourceTraceId: detail.snapshot.summary.sourceTraceId,
    evidenceCompleteness: detail.snapshot.summary.completeness,
  };
}

export function pinnedFailureSummary(input: {
  initialLoading: boolean;
  selectedSummary: FailureSummary | null;
  items: FailureSummary[];
}): FailureSummary | null {
  if (
    input.initialLoading ||
    !input.selectedSummary ||
    input.items.some((item) => item.id === input.selectedSummary?.id)
  ) {
    return null;
  }
  return input.selectedSummary;
}

export function mergeFailureSummaries(
  existing: FailureSummary[],
  incoming: FailureSummary[],
): FailureSummary[] {
  const byId = new Map(existing.map((item) => [item.id, item]));
  for (const item of incoming) byId.set(item.id, item);
  return [...byId.values()].sort((left, right) => {
    const byActivity = right.lastActivityAt.localeCompare(left.lastActivityAt);
    return byActivity !== 0 ? byActivity : right.id.localeCompare(left.id);
  });
}

export type FailureSelectionDecision =
  { kind: "preserve" } | { kind: "replace"; failureId?: FailureSummary["id"] };

export function reconcileFailureSelection(input: {
  selectedId?: string;
  selectedSummary: FailureSummary | null;
  items: FailureSummary[];
  filters: FailureInboxFilters;
  policy: "preserve" | "filter";
}): FailureSelectionDecision {
  if (!input.selectedId) {
    return { kind: "replace", failureId: input.items[0]?.id };
  }
  if (input.policy === "preserve") return { kind: "preserve" };
  const selected =
    input.items.find((item) => item.id === input.selectedId) ??
    input.selectedSummary;
  if (selected && failureMatchesFilters(selected, input.filters)) {
    return { kind: "preserve" };
  }
  return { kind: "replace", failureId: input.items[0]?.id };
}
