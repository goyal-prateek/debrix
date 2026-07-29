import { invoke } from "@tauri-apps/api/core";
import {
  GitBranch,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  ORIGINAL_LINEAGE_ID,
  type LineageId,
} from "../lib/branchLineage";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import type {
  BranchAttempt,
  BranchControlView,
  BranchId,
  BranchWorkspaceNode,
  ControlledBranch,
  FailureDetail,
} from "../lib/types";
import { useElementWidth } from "../lib/useElementWidth";
import { BranchCreateDialog } from "./BranchCreateDialog";
import { BranchInspector } from "./BranchInspector";
import { BranchLineageTree } from "./BranchLineageTree";
import { BreakpointWorkspace } from "./BreakpointWorkspace";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  detail: FailureDetail;
  targetBranchId?: string;
  targetOccurrenceId?: string;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onReload: () => Promise<FailureDetail>;
  onTryAnotherChange?: (parentBranchId: BranchId | null) => void;
};

function safeError(value: unknown): FailureErrorPresentation {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
}

export function FailureBranches({
  detail,
  targetBranchId,
  targetOccurrenceId,
  onOpenTrace,
  onReload,
  onTryAnotherChange,
}: Props) {
  const failureId = detail.failure.id;
  const [containerRef, width] = useElementWidth<HTMLDivElement>();
  const compact = width > 0 && width < 1120;
  const [pane, setPane] = useState<"lineage" | "details">("lineage");
  const [lineageCollapsed, setLineageCollapsed] = useState(false);
  const [view, setView] = useState<BranchControlView | null>(null);
  const [selectedId, setSelectedId] = useState<LineageId>(
    ORIGINAL_LINEAGE_ID,
  );
  const [workspace, setWorkspace] = useState<BranchWorkspaceNode | null>(null);
  const [workspaceLoading, setWorkspaceLoading] = useState(false);
  const [workspaceRefresh, setWorkspaceRefresh] = useState(0);
  const [branchDialog, setBranchDialog] = useState<{
    parentBranchId: BranchId | null;
    label: string;
    trigger: HTMLButtonElement;
  } | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);
  const focusedTargetRef = useRef<string | null>(null);

  const refresh = useCallback(
    async (announce = false) => {
      if (announce) setRefreshing(true);
      try {
        const next = await invoke<BranchControlView>(
          "get_branch_control_view",
          { failureId },
        );
        setView(next);
        setError(null);
        setSelectedId((current) =>
          current === ORIGINAL_LINEAGE_ID ||
          next.graph.nodes.some((node) => node.branch.id === current)
            ? current
            : ORIGINAL_LINEAGE_ID,
        );
      } catch (value) {
        setError(safeError(value));
      } finally {
        if (announce) setRefreshing(false);
      }
    },
    [failureId],
  );

  useEffect(() => {
    setSelectedId(
      targetBranchId ? (targetBranchId as BranchId) : ORIGINAL_LINEAGE_ID,
    );
    setWorkspace(null);
    setPane(targetBranchId ? "details" : "lineage");
    setError(null);
    focusedTargetRef.current = null;
    void refresh();
  }, [failureId, refresh, targetBranchId]);

  useEffect(() => {
    if (!view?.activeAttempt) return;
    const timer = window.setInterval(() => void refresh(), 750);
    return () => window.clearInterval(timer);
  }, [refresh, view?.activeAttempt]);

  const selectedWorkspaceVersion =
    selectedId === ORIGINAL_LINEAGE_ID
      ? null
      : (() => {
          const node = view?.graph.nodes.find(
            (value) => value.branch.id === selectedId,
          );
          return node
            ? `${node.branch.updatedAt}:${node.latestAttempt?.updatedAt ?? ""}:${node.latestOccurrenceState ?? ""}`
            : null;
        })();

  useEffect(() => {
    if (selectedId === ORIGINAL_LINEAGE_ID) {
      setWorkspace(null);
      setWorkspaceLoading(false);
      return;
    }
    let current = true;
    setWorkspaceLoading(true);
    void invoke<BranchWorkspaceNode>("get_branch_workspace_node", {
      input: { failureId, branchId: selectedId },
    })
      .then((value) => {
        if (current) setWorkspace(value);
      })
      .catch((value) => {
        if (current) setError(safeError(value));
      })
      .finally(() => {
        if (current) setWorkspaceLoading(false);
      });
    return () => {
      current = false;
    };
  }, [failureId, selectedId, selectedWorkspaceVersion, workspaceRefresh]);

  useEffect(() => {
    if (!view || !targetBranchId || selectedId !== targetBranchId) return;
    if (!view.graph.nodes.some((node) => node.branch.id === targetBranchId)) {
      return;
    }
    const focusKey = `${failureId}:${targetBranchId}:${targetOccurrenceId ?? "branch"}`;
    if (focusedTargetRef.current === focusKey) return;

    let headingId = "branch-detail-heading";
    if (targetOccurrenceId) {
      if (
        view.activeAttempt?.branchId !== targetBranchId ||
        view.activeAttempt.status !== "waiting" ||
        view.occurrence?.id !== targetOccurrenceId
      ) {
        return;
      }
      headingId = "breakpoint-workspace-heading";
    } else if (workspaceLoading || !workspace) {
      return;
    }

    const frame = window.requestAnimationFrame(() => {
      const heading = document.getElementById(headingId);
      if (!heading) return;
      heading.focus();
      focusedTargetRef.current = focusKey;
    });
    return () => window.cancelAnimationFrame(frame);
  }, [
    failureId,
    selectedId,
    targetBranchId,
    targetOccurrenceId,
    view,
    workspace,
    workspaceLoading,
  ]);

  const select = (id: LineageId, hasChildren: boolean) => {
    setSelectedId(id);
    if (compact && !hasChildren) setPane("details");
  };

  const branchFrom = (
    parentId: LineageId,
    label: string,
    trigger: HTMLButtonElement,
  ) => {
    if (onTryAnotherChange) {
      onTryAnotherChange(
        parentId === ORIGINAL_LINEAGE_ID ? null : (parentId as BranchId),
      );
      return;
    }
    setBranchDialog({
      parentBranchId:
        parentId === ORIGINAL_LINEAGE_ID ? null : (parentId as BranchId),
      label,
      trigger,
    });
  };

  const arm = useCallback(
    async (branchId: BranchId) => {
      setBusy(true);
      setError(null);
      try {
        await invoke<BranchAttempt>("arm_controlled_branch", {
          input: { branchId },
        });
        await refresh();
        await onReload();
      } catch (value) {
        setError(safeError(value));
      } finally {
        setBusy(false);
      }
    },
    [onReload, refresh],
  );

  const onCreated = async (branch: ControlledBranch) => {
    await refresh();
    await onReload();
    setSelectedId(branch.id);
    setPane("details");
  };

  return (
    <div
      ref={containerRef}
      className="min-h-0 flex-1 overflow-auto bg-bg"
    >
      <div className="mx-auto max-w-[96rem] space-y-3 p-4 sm:p-5">
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <GitBranch size={16} className="text-primary" aria-hidden />
              <h2 className="text-sm font-semibold text-fg">
                Controlled branches
              </h2>
            </div>
            <p className="mt-1 max-w-3xl text-xs leading-5 text-muted-foreground">
              Original evidence anchors every experiment. Select a node to
              inspect its divergence, provenance, result, and durable attempt
              history.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {!compact && view ? (
              <Button
                size="sm"
                variant="ghost"
                aria-pressed={lineageCollapsed}
                onClick={() => setLineageCollapsed((value) => !value)}
              >
                {lineageCollapsed ? (
                  <PanelLeftOpen size={14} aria-hidden />
                ) : (
                  <PanelLeftClose size={14} aria-hidden />
                )}
                {lineageCollapsed ? "Show lineage" : "Hide lineage"}
              </Button>
            ) : null}
            <Button
              size="sm"
              variant="ghost"
              disabled={refreshing}
              onClick={() => void refresh(true)}
            >
              <RefreshCw
                size={14}
                className={
                  refreshing
                    ? "animate-spin motion-reduce:animate-none"
                    : ""
                }
                aria-hidden
              />
              Refresh
            </Button>
          </div>
        </header>

        {error ? (
          <StatusBanner tone={error.retryable ? "warning" : "failure"}>
            <p className="font-medium">{error.title}</p>
            <p className="mt-1 text-xs">{error.message}</p>
          </StatusBanner>
        ) : null}

        {view?.activeAttempt ? (
          <BreakpointWorkspace
            view={view}
            onChanged={async () => {
              await refresh();
              await onReload();
            }}
          />
        ) : null}

        {compact ? (
          <div
            className="sticky top-0 z-10 flex rounded-md border border-border bg-panel p-1"
            role="tablist"
            aria-label="Branch workspace panes"
          >
            {(["lineage", "details"] as const).map((value) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={pane === value}
                onClick={() => setPane(value)}
                className={`flex-1 cursor-pointer rounded px-3 py-2 text-xs font-medium focus-visible:outline-2 focus-visible:outline-ring ${
                  pane === value
                    ? "bg-surface-active text-fg"
                    : "text-muted-foreground hover:text-fg"
                }`}
              >
                {value === "lineage" ? "Lineage" : "Details"}
              </button>
            ))}
          </div>
        ) : null}

        {!view ? (
          <div className="rounded-lg border border-dashed border-border p-8 text-center">
            <p className="text-sm font-medium text-fg">
              Loading branch workspace…
            </p>
          </div>
        ) : (
          <div
            className={
              compact
                ? "min-h-[28rem]"
                : lineageCollapsed
                  ? "min-h-[34rem]"
                  : "grid min-h-[34rem] grid-cols-[minmax(26rem,1.15fr)_minmax(22rem,0.85fr)] gap-3"
            }
          >
            {(compact ? pane === "lineage" : !lineageCollapsed) ? (
              <BranchLineageTree
                graph={view.graph}
                selectedId={selectedId}
                activeBranchId={view.activeAttempt?.branchId ?? null}
                compact={compact}
                onSelect={select}
              />
            ) : null}
            {!compact || pane === "details" ? (
              <BranchInspector
                detail={detail}
                graph={view.graph}
                selectedId={selectedId}
                workspace={workspace}
                loading={workspaceLoading}
                hasActiveAttempt={Boolean(view.activeAttempt) || busy}
                onBranchFrom={branchFrom}
                onArm={arm}
                guidedExperiments={Boolean(onTryAnotherChange)}
                onOpenTrace={onOpenTrace}
                onChanged={async () => {
                  setWorkspaceRefresh((value) => value + 1);
                  await refresh();
                  await onReload();
                }}
              />
            ) : null}
          </div>
        )}
      </div>

      {branchDialog && !onTryAnotherChange ? (
        <BranchCreateDialog
          open
          failureId={failureId}
          parentBranchId={branchDialog.parentBranchId}
          baselineLabel={branchDialog.label}
          returnFocusElement={branchDialog.trigger}
          onClose={() => setBranchDialog(null)}
          onCreated={onCreated}
        />
      ) : null}

      <p className="sr-only" aria-live="polite">
        {busy ? "Saving controlled branch state" : "Branch workspace ready"}
      </p>
    </div>
  );
}
