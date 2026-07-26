import { describe, expect, it } from "vitest";
import type { FailureDetail, FailureSummary } from "./types";
import {
  DEFAULT_FAILURE_FILTERS,
  expandFiltersForFailure,
  failureMatchesFilters,
  listInputForFilters,
  mergeFailureSummaries,
  pinnedFailureSummary,
  reconcileFailureSelection,
  selectedSummaryFromDetail,
  shouldShowFailureListSkeleton,
  shouldUseFailureListSkeletonForRequest,
} from "./failureInbox";

const FAILURE_A = "failure_01arz3ndektsv4rrffq69g5fav" as const;
const FAILURE_B = "failure_01arz3ndektsv4rrffq69g5fb0" as const;

function summary(
  id: typeof FAILURE_A | typeof FAILURE_B,
  overrides: Partial<FailureSummary> = {},
): FailureSummary {
  return {
    id,
    displayNumber: id === FAILURE_A ? 42 : 41,
    title: id === FAILURE_A ? "Agent timed out" : "Tool returned an error",
    status: "investigating",
    ownerLabel: null,
    version: 1,
    createdAt: "2026-07-23T01:30:00.000Z",
    updatedAt: "2026-07-23T01:30:00.000Z",
    lastActivityAt: "2026-07-23T01:30:00.000Z",
    outcomeContractState: "not_defined",
    sourceTraceId: id === FAILURE_A ? "a".repeat(32) : "b".repeat(32),
    evidenceCompleteness: "complete",
    ...overrides,
  };
}

function detail(overrides: Partial<FailureSummary> = {}): FailureDetail {
  const item = summary(FAILURE_A, overrides);
  return {
    failure: item,
    snapshot: {
      summary: {
        id: "snapshot_01arz3ndektsv4rrffq69g5fav",
        sourceTraceId: item.sourceTraceId,
        schemaVersion: 1,
        capturedAt: "2026-07-23T01:30:00.000Z",
        completeness: item.evidenceCompleteness,
        partialReasons: [],
        digestSha256: "c".repeat(64),
        spanCount: 1,
        attributeCount: 2,
        eventCount: 3,
        payloadCount: 4,
      },
      trace: {
        traceId: item.sourceTraceId,
        serviceName: "checkout",
        agentName: null,
        startedAtNs: 1_753_233_091_000_000_000,
        endedAtNs: 1_753_233_092_000_000_000,
        reportedSpanCount: 1,
        hasOtelError: true,
        manualFailed: false,
      },
      spans: [],
      payloadPins: [],
    },
    traceLinks: [],
    notes: [],
    hypotheses: [],
    experimentPlans: [],
    reproductions: [],
    activity: [],
  };
}

describe("Failure inbox filters", () => {
  it("serializes Active with owner omission by default", () => {
    expect(listInputForFilters(DEFAULT_FAILURE_FILTERS)).toEqual({
      statuses: ["investigating", "paused"],
      limit: 50,
    });
  });

  it("preserves owner omission, null, and normalized exact values", () => {
    expect(
      listInputForFilters({
        status: "all",
        owner: { kind: "unassigned" },
      }),
    ).toEqual({ statuses: [], ownerLabel: null, limit: 50 });
    expect(
      listInputForFilters({
        status: "fixed",
        owner: { kind: "all" },
      }),
    ).toEqual({ statuses: ["fixed"], limit: 50 });
    expect(
      listInputForFilters({
        status: "dismissed",
        owner: { kind: "exact", label: "  Platform  " },
      }),
    ).toEqual({
      statuses: ["dismissed"],
      ownerLabel: "Platform",
      limit: 50,
    });
  });

  it("matches the current filters and minimally broadens direct links", () => {
    const dismissedOwned = summary(FAILURE_A, {
      status: "dismissed",
      ownerLabel: "Platform",
    });
    expect(failureMatchesFilters(dismissedOwned, DEFAULT_FAILURE_FILTERS)).toBe(
      false,
    );
    const expanded = expandFiltersForFailure(
      {
        status: "active",
        owner: { kind: "unassigned" },
      },
      dismissedOwned,
    );
    expect(expanded).toEqual({
      status: "all",
      owner: { kind: "all" },
    });
    expect(failureMatchesFilters(dismissedOwned, expanded)).toBe(true);
  });

  it("uses Active as the narrowest status expansion when possible", () => {
    expect(
      expandFiltersForFailure(
        {
          status: "investigating",
          owner: { kind: "exact", label: "Platform" },
        },
        summary(FAILURE_A, {
          status: "paused",
          ownerLabel: "Platform",
        }),
      ),
    ).toEqual({
      status: "active",
      owner: { kind: "exact", label: "Platform" },
    });
  });
});

describe("Failure inbox rows", () => {
  it("keeps initial list hydration in one visual phase", () => {
    expect(
      shouldUseFailureListSkeletonForRequest({
        reason: "focus",
        listHasSettled: false,
        hasVisibleContent: true,
      }),
    ).toBe(true);
    expect(
      pinnedFailureSummary({
        initialLoading: true,
        selectedSummary: summary(FAILURE_A),
        items: [],
      }),
    ).toBeNull();
  });

  it("keeps a pinned selection stable during later background refreshes", () => {
    expect(
      shouldUseFailureListSkeletonForRequest({
        reason: "focus",
        listHasSettled: true,
        hasVisibleContent: true,
      }),
    ).toBe(false);
    expect(
      pinnedFailureSummary({
        initialLoading: false,
        selectedSummary: summary(FAILURE_A),
        items: [],
      }),
    ).toEqual(summary(FAILURE_A));
  });

  it("de-duplicates a pinned selection once its list page is available", () => {
    expect(
      pinnedFailureSummary({
        initialLoading: false,
        selectedSummary: summary(FAILURE_A),
        items: [summary(FAILURE_A)],
      }),
    ).toBeNull();
  });

  it("shows list skeletons only while a cold inbox has no renderable row", () => {
    expect(
      shouldShowFailureListSkeleton({
        initialLoading: true,
        itemCount: 0,
        hasPinned: false,
      }),
    ).toBe(true);
    expect(
      shouldShowFailureListSkeleton({
        initialLoading: true,
        itemCount: 0,
        hasPinned: true,
      }),
    ).toBe(false);
    expect(
      shouldShowFailureListSkeleton({
        initialLoading: true,
        itemCount: 1,
        hasPinned: false,
      }),
    ).toBe(false);
  });

  it("synthesizes a validated summary from selected detail", () => {
    expect(selectedSummaryFromDetail(detail())).toEqual(summary(FAILURE_A));
  });

  it("de-duplicates cursor pages and replaces stale summaries", () => {
    const stale = summary(FAILURE_A);
    const refreshed = summary(FAILURE_A, {
      version: 2,
      lastActivityAt: "2026-07-23T02:30:00.000Z",
    });
    expect(
      mergeFailureSummaries(
        [stale],
        [summary(FAILURE_B), refreshed, summary(FAILURE_B)],
      ),
    ).toEqual([refreshed, summary(FAILURE_B)]);
  });

  it("replace-selects the newest row for a bare inbox", () => {
    expect(
      reconcileFailureSelection({
        selectedId: undefined,
        selectedSummary: null,
        items: [summary(FAILURE_A), summary(FAILURE_B)],
        filters: DEFAULT_FAILURE_FILTERS,
        policy: "preserve",
      }),
    ).toEqual({ kind: "replace", failureId: FAILURE_A });
  });

  it("keeps an empty bare inbox unselected", () => {
    expect(
      reconcileFailureSelection({
        selectedId: undefined,
        selectedSummary: null,
        items: [],
        filters: DEFAULT_FAILURE_FILTERS,
        policy: "preserve",
      }),
    ).toEqual({ kind: "replace", failureId: undefined });
  });

  it("preserves an included selection and reselects when a filter excludes it", () => {
    expect(
      reconcileFailureSelection({
        selectedId: FAILURE_A,
        selectedSummary: summary(FAILURE_A),
        items: [summary(FAILURE_B)],
        filters: DEFAULT_FAILURE_FILTERS,
        policy: "filter",
      }),
    ).toEqual({ kind: "preserve" });

    expect(
      reconcileFailureSelection({
        selectedId: FAILURE_A,
        selectedSummary: summary(FAILURE_A),
        items: [
          summary(FAILURE_B, {
            status: "dismissed",
          }),
        ],
        filters: {
          status: "dismissed",
          owner: { kind: "all" },
        },
        policy: "filter",
      }),
    ).toEqual({ kind: "replace", failureId: FAILURE_B });
  });

  it("keeps direct deep-link selection pinned outside the loaded page", () => {
    expect(
      reconcileFailureSelection({
        selectedId: FAILURE_A,
        selectedSummary: summary(FAILURE_A, { status: "dismissed" }),
        items: [summary(FAILURE_B)],
        filters: DEFAULT_FAILURE_FILTERS,
        policy: "preserve",
      }),
    ).toEqual({ kind: "preserve" });
  });
});
