import * as Dialog from "@radix-ui/react-dialog";
import { invoke } from "@tauri-apps/api/core";
import { List, RefreshCw, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  DEFAULT_FAILURE_FILTERS,
  expandFiltersForFailure,
  failureMatchesFilters,
  listInputForFilters,
  mergeFailureSummaries,
  pinnedFailureSummary,
  reconcileFailureSelection,
  selectedSummaryFromDetail,
  shouldUseFailureListSkeletonForRequest,
  type FailureInboxFilters,
  type FailureListLoadReason,
  type FailureOwnerFilter,
  type FailureStatusFilter,
} from "../lib/failureInbox";
import {
  coerceFailureServiceError,
  isFailureId,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import type {
  FailureDetail,
  FailureId,
  FailureSummary,
  ListFailuresPage,
  ReplaySession,
} from "../lib/types";
import type {
  FailureExperimentSection,
  FailureWorkspaceView,
} from "../app/router";
import { useMediaQuery } from "../lib/useMediaQuery";
import { FailureListPane } from "./FailureListPane";
import { FailureWorkspace } from "./FailureWorkspace";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  failureId?: string;
  failureView: FailureWorkspaceView;
  investigationOpen?: boolean;
  experimentSection?: FailureExperimentSection;
  branchId?: string;
  occurrenceId?: string;
  onNavigateFailure: (
    failureId?: FailureId,
    replace?: boolean,
    view?: FailureWorkspaceView,
  ) => void;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onOpenTraces: () => void;
  onRegisterLeaveGuard: (guard: (() => Promise<boolean>) | null) => void;
  activeReplay: ReplaySession | null;
  onReplayStateChanged: () => Promise<void>;
};

type DetailError = {
  presentation: FailureErrorPresentation;
  code?: string;
};

function presentError(value: unknown): DetailError {
  const structured = coerceFailureServiceError(value);
  if (structured?.code === "EVIDENCE_CORRUPT") {
    return {
      code: structured.code,
      presentation: {
        title: "Recorded evidence is unavailable",
        message:
          "Debrix could not verify this Failure’s frozen evidence, so the workspace was not rendered.",
        retryable: false,
      },
    };
  }
  return structured
    ? {
        presentation: presentFailureError(structured),
        code: structured.code,
      }
    : { presentation: presentUnknownFailureError() };
}

function filtersEqual(
  left: FailureInboxFilters,
  right: FailureInboxFilters,
): boolean {
  if (left.status !== right.status || left.owner.kind !== right.owner.kind) {
    return false;
  }
  return (
    left.owner.kind !== "exact" ||
    (right.owner.kind === "exact" && left.owner.label === right.owner.label)
  );
}

function DetailSkeleton() {
  return (
    <div
      className="mx-auto w-full max-w-4xl space-y-3 px-4 py-5 sm:px-6"
      aria-busy="true"
      aria-label="Loading Failure"
    >
      <div className="h-48 animate-pulse border border-border bg-panel" />
      <div className="h-32 animate-pulse border border-border bg-panel" />
    </div>
  );
}

export function FailureInbox({
  failureId,
  failureView,
  investigationOpen,
  experimentSection,
  branchId,
  occurrenceId,
  onNavigateFailure,
  onOpenTrace,
  onOpenTraces,
  onRegisterLeaveGuard,
  activeReplay,
  onReplayStateChanged,
}: Props) {
  const narrow = useMediaQuery("(max-width: 880px)");
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [filters, setFilters] = useState<FailureInboxFilters>(
    DEFAULT_FAILURE_FILTERS,
  );
  const [items, setItems] = useState<FailureSummary[]>([]);
  const [nextCursor, setNextCursor] = useState<string | null>(null);
  const [initialLoading, setInitialLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [listError, setListError] = useState<FailureErrorPresentation | null>(
    null,
  );
  const [pageError, setPageError] = useState<FailureErrorPresentation | null>(
    null,
  );
  const [hasAnyFailure, setHasAnyFailure] = useState<boolean | null>(null);
  const [detail, setDetail] = useState<FailureDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<DetailError | null>(null);
  const [announcement, setAnnouncement] = useState("");

  const filtersRef = useRef(filters);
  const itemsRef = useRef(items);
  const detailRef = useRef(detail);
  const failureIdRef = useRef(failureId);
  const failureViewRef = useRef(failureView);
  const nextCursorRef = useRef(nextCursor);
  const listRequestRef = useRef(0);
  const listGenerationRef = useRef(0);
  const listHasSettledRef = useRef(false);
  const detailRequestRef = useRef(0);
  const loadingMoreRef = useRef(false);
  const pendingInternalRouteRef = useRef<string | null>(null);
  const selectionPolicyRef = useRef<"preserve" | "filter">("preserve");
  const leaveGuardRef = useRef<(() => Promise<boolean>) | null>(null);
  const onNavigateFailureRef = useRef(onNavigateFailure);

  useEffect(() => {
    filtersRef.current = filters;
  }, [filters]);
  useEffect(() => {
    itemsRef.current = items;
  }, [items]);
  useEffect(() => {
    detailRef.current = detail;
  }, [detail]);
  useEffect(() => {
    failureIdRef.current = failureId;
  }, [failureId]);
  useEffect(() => {
    failureViewRef.current = failureView;
  }, [failureView]);
  useEffect(() => {
    nextCursorRef.current = nextCursor;
  }, [nextCursor]);
  useEffect(() => {
    onNavigateFailureRef.current = onNavigateFailure;
  }, [onNavigateFailure]);

  const navigateInternal = useCallback(
    (id?: FailureId, replace = false, view?: FailureWorkspaceView) => {
      const perform = () => {
        pendingInternalRouteRef.current = id ?? "";
        onNavigateFailureRef.current(
          id,
          replace,
          id
            ? (view ??
                (failureIdRef.current ? failureViewRef.current : "evidence"))
            : undefined,
        );
      };
      const changingFailure =
        Boolean(failureIdRef.current) && id !== failureIdRef.current;
      if (changingFailure && leaveGuardRef.current) {
        void leaveGuardRef.current().then((ready) => {
          if (ready) perform();
        });
      } else {
        perform();
      }
    },
    [],
  );

  const beforeLeave = useCallback(async () => {
    return leaveGuardRef.current ? leaveGuardRef.current() : true;
  }, []);

  const registerBeforeLeave = useCallback(
    (guard: (() => Promise<boolean>) | null) => {
      leaveGuardRef.current = guard;
      onRegisterLeaveGuard(guard);
    },
    [onRegisterLeaveGuard],
  );

  const loadDetail = useCallback(
    async (
      id: FailureId,
      options: { expandFilters: boolean; preserveDetail?: boolean },
    ) => {
      const requestId = ++detailRequestRef.current;
      setDetailError(null);
      setDetailLoading(true);
      if (!options.preserveDetail) setDetail(null);
      try {
        const value = await invoke<FailureDetail>("get_failure", {
          failureId: id,
        });
        if (
          requestId !== detailRequestRef.current ||
          failureIdRef.current !== id
        ) {
          return;
        }
        setDetail(value);
        setDetailError(null);
        if (options.expandFilters) {
          const selected = selectedSummaryFromDetail(value);
          const expanded = expandFiltersForFailure(
            filtersRef.current,
            selected,
          );
          if (!filtersEqual(filtersRef.current, expanded)) {
            selectionPolicyRef.current = "preserve";
            setFilters(expanded);
          }
        }
      } catch (value) {
        if (
          requestId !== detailRequestRef.current ||
          failureIdRef.current !== id
        ) {
          return;
        }
        setDetail(null);
        setDetailError(presentError(value));
      } finally {
        if (
          requestId === detailRequestRef.current &&
          failureIdRef.current === id
        ) {
          setDetailLoading(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    setDrawerOpen(false);
    const internallyRequested = pendingInternalRouteRef.current === failureId;
    pendingInternalRouteRef.current = null;
    if (!failureId) {
      detailRequestRef.current += 1;
      setDetail(null);
      setDetailError(null);
      setDetailLoading(false);
      return;
    }
    if (!isFailureId(failureId)) {
      detailRequestRef.current += 1;
      setDetail(null);
      setDetailLoading(false);
      setDetailError({
        presentation: {
          title: "Invalid Failure ID",
          message: "Failure IDs use failure_ followed by a lowercase ULID.",
          retryable: false,
        },
      });
      return;
    }
    void loadDetail(failureId, {
      expandFilters: !internallyRequested,
    });
  }, [failureId, loadDetail]);

  const probeAnyFailure = useCallback(async (requestId: number) => {
    try {
      const page = await invoke<ListFailuresPage>("list_failures", {
        input: { statuses: [], limit: 1 },
      });
      if (requestId === listRequestRef.current) {
        setHasAnyFailure(page.items.length > 0);
      }
    } catch {
      if (requestId === listRequestRef.current) setHasAnyFailure(null);
    }
  }, []);

  const loadFirstPage = useCallback(
    async (reason: FailureListLoadReason) => {
      const requestId = ++listRequestRef.current;
      const generation = ++listGenerationRef.current;
      const requestFilters = filtersRef.current;
      const hasVisibleContent =
        itemsRef.current.length > 0 || detailRef.current !== null;
      setListError(null);
      setPageError(null);
      if (reason === "filters") {
        listHasSettledRef.current = false;
        setItems([]);
        setNextCursor(null);
        itemsRef.current = [];
        nextCursorRef.current = null;
      }
      setInitialLoading(
        shouldUseFailureListSkeletonForRequest({
          reason,
          listHasSettled: listHasSettledRef.current,
          hasVisibleContent,
        }),
      );
      if (reason !== "filters") setRefreshing(true);
      try {
        const page = await invoke<ListFailuresPage>("list_failures", {
          input: listInputForFilters(requestFilters),
        });
        if (
          requestId !== listRequestRef.current ||
          generation !== listGenerationRef.current
        ) {
          return;
        }
        setItems(page.items);
        setNextCursor(page.nextCursor);
        itemsRef.current = page.items;
        nextCursorRef.current = page.nextCursor;
        setHasAnyFailure(page.items.length > 0 ? true : null);

        const selectedId = failureIdRef.current;
        const selection = reconcileFailureSelection({
          selectedId,
          selectedSummary: detailRef.current
            ? selectedSummaryFromDetail(detailRef.current)
            : null,
          items: page.items,
          filters: requestFilters,
          policy: selectionPolicyRef.current,
        });
        if (selection.kind === "replace") {
          navigateInternal(selection.failureId, true);
        }
        selectionPolicyRef.current = "preserve";

        if (selectedId && detailRef.current) {
          const fresh = page.items.find((item) => item.id === selectedId);
          const current = detailRef.current.failure;
          if (
            fresh &&
            (fresh.version !== current.version ||
              fresh.lastActivityAt !== current.lastActivityAt)
          ) {
            void loadDetail(fresh.id, {
              expandFilters: false,
              preserveDetail: true,
            });
          }
        }

        if (page.items.length === 0) void probeAnyFailure(requestId);
        setAnnouncement(
          page.items.length === 1
            ? "1 Failure loaded."
            : `${page.items.length} Failures loaded.`,
        );
      } catch (value) {
        if (requestId !== listRequestRef.current) return;
        setListError(presentError(value).presentation);
      } finally {
        if (requestId === listRequestRef.current) {
          listHasSettledRef.current = true;
          setInitialLoading(false);
          setRefreshing(false);
        }
      }
    },
    [loadDetail, navigateInternal, probeAnyFailure],
  );

  useEffect(() => {
    void loadFirstPage("filters");
  }, [filters, loadFirstPage]);

  useEffect(() => {
    const onFocus = () => void loadFirstPage("focus");
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadFirstPage]);

  const loadMore = useCallback(async () => {
    const cursor = nextCursorRef.current;
    if (!cursor || loadingMoreRef.current) return;
    loadingMoreRef.current = true;
    setLoadingMore(true);
    setPageError(null);
    const generation = listGenerationRef.current;
    try {
      const page = await invoke<ListFailuresPage>("list_failures", {
        input: listInputForFilters(filtersRef.current, cursor),
      });
      if (generation !== listGenerationRef.current) return;
      setItems((current) => {
        const merged = mergeFailureSummaries(current, page.items);
        itemsRef.current = merged;
        return merged;
      });
      setNextCursor(page.nextCursor);
      nextCursorRef.current = page.nextCursor;
      setAnnouncement(
        page.items.length === 1
          ? "1 more Failure loaded."
          : `${page.items.length} more Failures loaded.`,
      );
    } catch (value) {
      if (generation === listGenerationRef.current) {
        setPageError(presentError(value).presentation);
      }
    } finally {
      setLoadingMore(false);
      loadingMoreRef.current = false;
    }
  }, []);

  const changeStatus = (status: FailureStatusFilter) => {
    selectionPolicyRef.current = "filter";
    setFilters((current) => ({ ...current, status }));
  };

  const changeOwner = (owner: FailureOwnerFilter) => {
    selectionPolicyRef.current = "filter";
    setFilters((current) => ({ ...current, owner }));
  };

  const selectFailure = (id: FailureId) => {
    navigateInternal(id, false);
    setDrawerOpen(false);
  };

  const selectedSummary = detail ? selectedSummaryFromDetail(detail) : null;
  const pinned = pinnedFailureSummary({
    initialLoading,
    selectedSummary,
    items,
  });
  const latest = items[0] ?? pinned;

  const commitNotebookDetail = useCallback((next: FailureDetail) => {
    detailRef.current = next;
    setDetail(next);
    const summary = selectedSummaryFromDetail(next);
    setItems((current) => {
      const withoutCurrent = current.filter((item) => item.id !== summary.id);
      const merged = failureMatchesFilters(summary, filtersRef.current)
        ? mergeFailureSummaries(withoutCurrent, [summary])
        : withoutCurrent;
      itemsRef.current = merged;
      return merged;
    });
  }, []);

  const reloadNotebookDetail = useCallback(async () => {
    const id = failureIdRef.current;
    if (!id || !isFailureId(id)) {
      throw new Error("The selected Failure is no longer available.");
    }
    const value = await invoke<FailureDetail>("get_failure", {
      failureId: id,
    });
    if (failureIdRef.current === id) commitNotebookDetail(value);
    return value;
  }, [commitNotebookDetail]);

  const listPane = (
    <FailureListPane
      filters={filters}
      items={items}
      pinned={pinned}
      selectedId={failureId}
      initialLoading={initialLoading}
      refreshing={refreshing}
      listError={listError}
      pageError={pageError}
      loadingMore={loadingMore}
      hasMore={nextCursor !== null}
      hasAnyFailure={hasAnyFailure}
      onStatusChange={changeStatus}
      onOwnerChange={changeOwner}
      onSelect={selectFailure}
      onRefresh={() => void loadFirstPage("refresh")}
      onRetryList={() => void loadFirstPage("retry")}
      onLoadMore={() => void loadMore()}
      onShowAllStatuses={() => changeStatus("all")}
      onOpenTraces={onOpenTraces}
    />
  );

  const detailPane = (
    <section
      className="flex min-h-0 flex-1 flex-col overflow-hidden bg-bg"
      aria-label="Selected Failure"
    >
      {detailLoading && !detail ? <DetailSkeleton /> : null}
      {detail ? (
        <FailureWorkspace
          detail={detail}
          view={failureView}
          investigationOpen={investigationOpen}
          experimentSection={experimentSection}
          branchId={branchId}
          occurrenceId={occurrenceId}
          onViewChange={(nextView) =>
            navigateInternal(detail.failure.id, true, nextView)
          }
          onOpenTrace={onOpenTrace}
          onEvidenceError={(value) => {
            setDetail(null);
            setDetailError(presentError(value));
          }}
          onBeforeLeave={beforeLeave}
          onDetailChange={commitNotebookDetail}
          onReload={reloadNotebookDetail}
          registerBeforeLeave={registerBeforeLeave}
          activeReplay={activeReplay}
          onReplayStateChanged={onReplayStateChanged}
          onOpenFailure={(id) =>
            navigateInternal(id, false, "experiments")
          }
        />
      ) : null}
      {!detailLoading && detailError ? (
        <div className="mx-auto w-full max-w-2xl overflow-y-auto px-4 py-10 sm:px-6">
          <StatusBanner
            tone={
              detailError.code === "EVIDENCE_CORRUPT" ? "warning" : "failure"
            }
          >
            <h2 className="font-semibold">{detailError.presentation.title}</h2>
            <p className="mt-1 text-xs leading-5">
              {detailError.presentation.message}
            </p>
          </StatusBanner>
          <div className="mt-4 flex flex-wrap gap-2">
            {detailError.presentation.retryable &&
            failureId &&
            isFailureId(failureId) ? (
              <Button
                size="sm"
                onClick={() =>
                  void loadDetail(failureId, { expandFilters: true })
                }
              >
                <RefreshCw size={14} aria-hidden />
                Retry
              </Button>
            ) : null}
            {latest && latest.id !== failureId ? (
              <Button
                size="sm"
                variant="secondary"
                onClick={() => navigateInternal(latest.id, true)}
              >
                Open latest Failure
              </Button>
            ) : null}
            <Button size="sm" variant="ghost" onClick={onOpenTraces}>
              Open Traces
            </Button>
          </div>
        </div>
      ) : null}
      {!failureId && !initialLoading && !detailError ? (
        <div className="flex min-h-56 items-center justify-center px-6 text-center">
          <div>
            <p className="text-sm font-medium text-fg">Select a Failure</p>
            <p className="mt-1 text-xs text-muted-foreground">
              Choose a durable investigation from the inbox.
            </p>
          </div>
        </div>
      ) : null}
    </section>
  );

  const narrowShowsList =
    !failureId && !detail && !detailLoading && !detailError;

  return (
    <section
      className="flex min-h-0 flex-1 overflow-hidden"
      aria-label="Failure workspace"
    >
      <p className="sr-only" aria-live="polite">
        {announcement}
      </p>
      {narrow ? (
        narrowShowsList ? (
          listPane
        ) : (
          <div className="flex min-h-0 flex-1 flex-col">
            <div className="border-b border-border bg-panel px-3 py-2">
              <Button size="sm" onClick={() => setDrawerOpen(true)}>
                <List size={14} aria-hidden />
                Browse Failures
              </Button>
            </div>
            {detailPane}
            <Dialog.Root open={drawerOpen} onOpenChange={setDrawerOpen}>
              <Dialog.Portal>
                <Dialog.Overlay className="fixed inset-0 z-[var(--z-drawer)] bg-overlay" />
                <Dialog.Content className="fixed inset-y-0 left-0 z-[calc(var(--z-drawer)+1)] flex w-[min(23rem,92vw)] flex-col border-r border-border bg-panel shadow-high outline-none">
                  <div className="flex h-11 shrink-0 items-center justify-between border-b border-border px-3">
                    <Dialog.Title className="text-sm font-semibold text-fg">
                      Browse Failures
                    </Dialog.Title>
                    <Dialog.Close asChild>
                      <Button
                        size="icon"
                        variant="ghost"
                        aria-label="Close Failure browser"
                      >
                        <X size={15} aria-hidden />
                      </Button>
                    </Dialog.Close>
                  </div>
                  <Dialog.Description className="sr-only">
                    Filter and select a durable Failure.
                  </Dialog.Description>
                  {listPane}
                </Dialog.Content>
              </Dialog.Portal>
            </Dialog.Root>
          </div>
        )
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(18rem,22rem)_minmax(0,1fr)]">
          <div className="flex min-h-0 border-r border-border">{listPane}</div>
          {detailPane}
        </div>
      )}
    </section>
  );
}
