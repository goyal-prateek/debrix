import { Inbox, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type {
  FailureInboxFilters,
  FailureOwnerFilter,
  FailureStatusFilter,
} from "../lib/failureInbox";
import { shouldShowFailureListSkeleton } from "../lib/failureInbox";
import type { FailureErrorPresentation } from "../lib/failureUi";
import type { FailureId, FailureStatus, FailureSummary } from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { cn } from "./ui/cn";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  filters: FailureInboxFilters;
  items: FailureSummary[];
  pinned: FailureSummary | null;
  selectedId?: string;
  initialLoading: boolean;
  refreshing: boolean;
  listError: FailureErrorPresentation | null;
  pageError: FailureErrorPresentation | null;
  loadingMore: boolean;
  hasMore: boolean;
  hasAnyFailure: boolean | null;
  onStatusChange: (status: FailureStatusFilter) => void;
  onOwnerChange: (owner: FailureOwnerFilter) => void;
  onSelect: (id: FailureId) => void;
  onRefresh: () => void;
  onRetryList: () => void;
  onLoadMore: () => void;
  onShowAllStatuses: () => void;
  onOpenTraces: () => void;
};

function statusTone(
  status: FailureStatus,
): "failed" | "warning" | "neutral" | "verified" {
  if (status === "investigating") return "failed";
  if (status === "paused") return "warning";
  if (status === "fixed") return "verified";
  return "neutral";
}

function statusLabel(status: FailureStatus): string {
  return status[0].toUpperCase() + status.slice(1);
}

function shortTraceId(traceId: string): string {
  if (traceId.length <= 16) return traceId;
  return `${traceId.slice(0, 8)}…${traceId.slice(-6)}`;
}

function FailureRow({
  item,
  selected,
  onSelect,
}: {
  item: FailureSummary;
  selected: boolean;
  onSelect: () => void;
}) {
  const activity = new Date(item.lastActivityAt);
  const localActivity = Number.isNaN(activity.valueOf())
    ? item.lastActivityAt
    : activity.toLocaleString();
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-current={selected ? "page" : undefined}
      className={cn(
        "w-full cursor-pointer border-b border-border px-3 py-3 text-left transition-colors",
        selected
          ? "bg-sidebar-active shadow-[inset_3px_0_0_var(--color-primary)]"
          : "hover:bg-surface-hover",
      )}
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="font-mono text-[10px] text-muted-foreground">
            Failure #{item.displayNumber}
          </p>
          <p className="mt-0.5 line-clamp-2 text-sm font-medium text-fg">
            {item.title}
          </p>
        </div>
        <Badge tone={statusTone(item.status)}>{statusLabel(item.status)}</Badge>
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-[10px] text-muted-foreground">
        <span>{item.ownerLabel ?? "Unassigned"}</span>
        <span aria-hidden>·</span>
        <span className="font-mono" title={item.sourceTraceId}>
          {shortTraceId(item.sourceTraceId)}
        </span>
        {item.evidenceCompleteness === "partial" ? (
          <>
            <span aria-hidden>·</span>
            <span className="text-warning-fg">Partial evidence</span>
          </>
        ) : null}
      </div>
      <time
        className="mt-1.5 block text-[10px] text-muted-foreground"
        dateTime={item.lastActivityAt}
        title={item.lastActivityAt}
      >
        {localActivity}
      </time>
    </button>
  );
}

function ListSkeleton() {
  return (
    <div aria-busy="true" aria-label="Loading Failures">
      {[0, 1, 2, 3].map((index) => (
        <div key={index} className="space-y-2 border-b border-border px-3 py-4">
          <div className="h-2.5 w-20 animate-pulse rounded bg-muted" />
          <div className="h-4 w-4/5 animate-pulse rounded bg-muted" />
          <div className="h-2.5 w-3/5 animate-pulse rounded bg-muted" />
        </div>
      ))}
    </div>
  );
}

export function FailureListPane({
  filters,
  items,
  pinned,
  selectedId,
  initialLoading,
  refreshing,
  listError,
  pageError,
  loadingMore,
  hasMore,
  hasAnyFailure,
  onStatusChange,
  onOwnerChange,
  onSelect,
  onRefresh,
  onRetryList,
  onLoadMore,
  onShowAllStatuses,
  onOpenTraces,
}: Props) {
  const [ownerMode, setOwnerMode] = useState(filters.owner.kind);
  const [ownerDraft, setOwnerDraft] = useState(
    filters.owner.kind === "exact" ? filters.owner.label : "",
  );
  const loadMoreRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    setOwnerMode(filters.owner.kind);
    if (filters.owner.kind === "exact") setOwnerDraft(filters.owner.label);
  }, [filters.owner]);

  useEffect(() => {
    const target = loadMoreRef.current;
    if (!target || !hasMore || pageError || loadingMore) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) onLoadMore();
      },
      { rootMargin: "160px 0px" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [hasMore, loadingMore, onLoadMore, pageError]);

  const applyOwner = (next: "all" | "unassigned" | "exact") => {
    setOwnerMode(next);
    if (next === "all") onOwnerChange({ kind: "all" });
    if (next === "unassigned") onOwnerChange({ kind: "unassigned" });
  };

  const submitExactOwner = (event: React.FormEvent) => {
    event.preventDefault();
    const label = ownerDraft.trim();
    if (label) onOwnerChange({ kind: "exact", label });
  };

  const hasVisibleRows = items.length > 0 || pinned !== null;
  const showSkeleton = shouldShowFailureListSkeleton({
    initialLoading,
    itemCount: items.length,
    hasPinned: pinned !== null,
  });
  const empty = !initialLoading && !listError && !hasVisibleRows;

  return (
    <section
      className="flex min-h-0 flex-1 flex-col bg-panel"
      aria-label="Failure list"
    >
      <div className="border-b border-border px-3 py-3">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-fg">Failure inbox</h2>
            <p className="mt-0.5 text-[11px] text-muted-foreground">
              Durable investigations, newest activity first.
            </p>
          </div>
          <Button
            size="icon"
            variant="ghost"
            onClick={onRefresh}
            disabled={refreshing}
            aria-label={refreshing ? "Refreshing Failures" : "Refresh Failures"}
            title="Refresh Failures"
          >
            <RefreshCw
              size={15}
              className={refreshing ? "animate-spin" : undefined}
              aria-hidden
            />
          </Button>
        </div>

        <div className="mt-3 grid grid-cols-2 gap-2">
          <label className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
            Status
            <select
              value={filters.status}
              onChange={(event) =>
                onStatusChange(event.target.value as FailureStatusFilter)
              }
              className="mt-1 h-8 w-full rounded-md border border-input bg-control px-2 text-xs normal-case tracking-normal text-fg outline-none focus:border-ring"
            >
              <option value="active">Active</option>
              <option value="investigating">Investigating</option>
              <option value="paused">Paused</option>
              <option value="dismissed">Dismissed</option>
              <option value="fixed">Fixed</option>
              <option value="all">All</option>
            </select>
          </label>
          <label className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
            Owner
            <select
              value={ownerMode}
              onChange={(event) =>
                applyOwner(event.target.value as "all" | "unassigned" | "exact")
              }
              className="mt-1 h-8 w-full rounded-md border border-input bg-control px-2 text-xs normal-case tracking-normal text-fg outline-none focus:border-ring"
            >
              <option value="all">All owners</option>
              <option value="unassigned">Unassigned</option>
              <option value="exact">Exact owner label</option>
            </select>
          </label>
        </div>
        {ownerMode === "exact" ? (
          <form
            className="mt-2 flex items-center gap-2"
            onSubmit={submitExactOwner}
          >
            <label className="sr-only" htmlFor="failure-owner-label">
              Exact owner label
            </label>
            <input
              id="failure-owner-label"
              value={ownerDraft}
              onChange={(event) => setOwnerDraft(event.target.value)}
              placeholder="Owner label"
              className="h-8 min-w-0 flex-1 rounded-md border border-input bg-control px-2 text-xs text-fg outline-none placeholder:text-muted-foreground focus:border-ring"
            />
            <Button size="sm" type="submit" disabled={!ownerDraft.trim()}>
              Apply
            </Button>
          </form>
        ) : null}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        {showSkeleton ? <ListSkeleton /> : null}
        {!showSkeleton && listError && !hasVisibleRows ? (
          <div className="space-y-3 p-3">
            <StatusBanner tone="failure">
              <p className="font-medium">{listError.title}</p>
              <p className="mt-1 text-xs">{listError.message}</p>
            </StatusBanner>
            {listError.retryable ? (
              <Button size="sm" onClick={onRetryList}>
                <RefreshCw size={14} aria-hidden />
                Retry
              </Button>
            ) : null}
          </div>
        ) : null}
        {!showSkeleton && listError && hasVisibleRows ? (
          <div className="m-3 flex items-start justify-between gap-3 border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger-fg">
            <span>{listError.message}</span>
            {listError.retryable ? (
              <button
                type="button"
                className="cursor-pointer font-medium underline underline-offset-2"
                onClick={onRetryList}
              >
                Retry
              </button>
            ) : null}
          </div>
        ) : null}

        {pinned ? (
          <div>
            <p className="border-b border-border bg-surface px-3 py-1.5 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Selected
            </p>
            <FailureRow
              item={pinned}
              selected={pinned.id === selectedId}
              onSelect={() => onSelect(pinned.id)}
            />
          </div>
        ) : null}

        {items.length > 0 ? (
          <div>
            {pinned ? (
              <p className="border-b border-border bg-surface px-3 py-1.5 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                Matching Failures
              </p>
            ) : null}
            {items.map((item) => (
              <FailureRow
                key={item.id}
                item={item}
                selected={item.id === selectedId}
                onSelect={() => onSelect(item.id)}
              />
            ))}
          </div>
        ) : null}

        {empty ? (
          <div className="px-5 py-10 text-center">
            <Inbox
              size={26}
              className="mx-auto text-muted-foreground"
              aria-hidden
            />
            <h3 className="mt-3 text-sm font-semibold text-fg">
              {hasAnyFailure === false
                ? "No Failures yet"
                : filters.status === "active"
                  ? "No active Failures"
                  : "No matching Failures"}
            </h3>
            <p className="mx-auto mt-1 max-w-xs text-xs leading-5 text-muted-foreground">
              {hasAnyFailure === false
                ? "Promote a trace to preserve it as a durable Failure."
                : filters.status === "active"
                  ? "Investigating and paused Failures will appear here."
                  : "Try a broader status or owner filter."}
            </p>
            <div className="mt-4 flex flex-wrap justify-center gap-2">
              {hasAnyFailure !== false && filters.status !== "all" ? (
                <Button size="sm" onClick={onShowAllStatuses}>
                  Show all statuses
                </Button>
              ) : null}
              <Button size="sm" variant="secondary" onClick={onOpenTraces}>
                Open Traces
              </Button>
            </div>
          </div>
        ) : null}

        {pageError ? (
          <div className="m-3 flex items-start justify-between gap-3 border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger-fg">
            <span>{pageError.message}</span>
            {pageError.retryable ? (
              <button
                type="button"
                className="cursor-pointer font-medium underline underline-offset-2"
                onClick={onLoadMore}
              >
                Retry
              </button>
            ) : null}
          </div>
        ) : null}

        {hasMore && !pageError ? (
          <div className="p-3 text-center">
            <Button
              ref={loadMoreRef}
              size="sm"
              variant="ghost"
              onClick={onLoadMore}
              disabled={loadingMore}
            >
              {loadingMore ? "Loading Failures…" : "Load more Failures"}
            </Button>
          </div>
        ) : null}
      </div>
    </section>
  );
}
