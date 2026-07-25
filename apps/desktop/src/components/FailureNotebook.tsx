import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  allowedFailureStatuses,
  createSerializedAutosaveQueue,
  mergeNotebookMutation,
  removeNotebookArtifact,
  type NotebookResource,
} from "../lib/failureNotebook";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type {
  DeleteFailureResult,
  Failure,
  FailureDetail,
  FailureExperimentPlan,
  FailureHypothesis,
  FailureMutationResult,
  FailureNote,
  FailurePatch,
  FailureStatus,
} from "../lib/types";
import { useElementWidth } from "../lib/useElementWidth";
import { Button } from "./ui/Button";
import { FailureActivity } from "./FailureActivity";
import { FailureArtifactSection } from "./FailureArtifactSection";

type Artifact = FailureNote | FailureHypothesis | FailureExperimentPlan;
type SaveState =
  | "idle"
  | "saving"
  | "saved"
  | "validation"
  | "error"
  | "conflict";

type Props = {
  detail: FailureDetail;
  onDetailChange: (detail: FailureDetail) => void;
  onReload: () => Promise<FailureDetail>;
  registerBeforeLeave: (
    guard: (() => Promise<boolean>) | null,
  ) => void;
};

function safeMessage(value: unknown): string {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured).message
    : presentUnknownFailureError().message;
}

function stateLabel(state: SaveState): string {
  if (state === "saving") return "Saving…";
  if (state === "saved") return "Saved";
  if (state === "validation") return "Validation error";
  if (state === "conflict") return "Conflict";
  if (state === "error") return "Retry needed";
  return "";
}

export function FailureNotebook({
  detail,
  onDetailChange,
  onReload,
  registerBeforeLeave,
}: Props) {
  const [containerRef, width] = useElementWidth<HTMLDivElement>();
  const compact = width > 0 && width < 760;
  const [pane, setPane] = useState<"current" | "activity">("current");
  const [title, setTitle] = useState(detail.failure.title);
  const [owner, setOwner] = useState(detail.failure.ownerLabel ?? "");
  const [failureState, setFailureState] = useState<SaveState>("idle");
  const [failureMessage, setFailureMessage] = useState("");
  const [conflictPatch, setConflictPatch] = useState<FailurePatch | null>(null);
  const detailRef = useRef(detail);
  const titleRef = useRef(title);
  const ownerRef = useRef(owner);
  const titleDirtyRef = useRef(false);
  const ownerDirtyRef = useRef(false);
  const failureTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const failureQueueRef = useRef(createSerializedAutosaveQueue());
  const artifactFlushersRef = useRef(
    new Map<string, () => Promise<boolean>>(),
  );

  useEffect(() => {
    detailRef.current = detail;
    if (!titleDirtyRef.current && failureState !== "conflict") {
      titleRef.current = detail.failure.title;
      setTitle(detail.failure.title);
    }
    if (!ownerDirtyRef.current && failureState !== "conflict") {
      const nextOwner = detail.failure.ownerLabel ?? "";
      ownerRef.current = nextOwner;
      setOwner(nextOwner);
    }
  }, [detail, failureState]);

  const commitDetail = useCallback(
    (next: FailureDetail) => {
      detailRef.current = next;
      onDetailChange(next);
    },
    [onDetailChange],
  );

  const reloadDetail = useCallback(async () => {
    const latest = await onReload();
    commitDetail(latest);
    return latest;
  }, [commitDetail, onReload]);

  const applyMutation = useCallback(
    (
      resource: NotebookResource,
      result: FailureMutationResult<
        Failure | FailureNote | FailureHypothesis | FailureExperimentPlan
      >,
    ) => {
      const merged = mergeNotebookMutation(
        detailRef.current,
        resource,
        result,
      );
      if (merged.kind === "reload") {
        void reloadDetail();
        return;
      }
      commitDetail(merged.detail);
    },
    [commitDetail, reloadDetail],
  );

  const runFailureSave = useCallback(
    async (explicitPatch?: FailurePatch): Promise<boolean> => {
      const current = detailRef.current.failure;
      const patch: FailurePatch = { ...explicitPatch };
      const capturedTitle = titleRef.current;
      const capturedOwner = ownerRef.current;
      if (titleDirtyRef.current) patch.title = capturedTitle;
      if (ownerDirtyRef.current) patch.ownerLabel = capturedOwner;

      if (patch.title !== undefined) {
        const length = Array.from(patch.title.trim()).length;
        if (length < 1 || length > 200) {
          setFailureState("validation");
          setFailureMessage("Title must contain 1–200 characters.");
          return false;
        }
      }
      if (
        patch.ownerLabel !== undefined &&
        patch.ownerLabel !== null &&
        Array.from(patch.ownerLabel.trim()).length > 120
      ) {
        setFailureState("validation");
        setFailureMessage("Owner is limited to 120 characters.");
        return false;
      }
      if (Object.keys(patch).length === 0) {
        return failureState !== "error" && failureState !== "validation";
      }

      setFailureState("saving");
      setFailureMessage("");
      try {
        const result = await invoke<FailureMutationResult<Failure>>(
          "update_failure",
          {
            input: {
              failureId: current.id,
              expectedVersion: current.version,
              patch,
            },
          },
        );
        applyMutation("failure", result);
        if (patch.title !== undefined && titleRef.current === capturedTitle) {
          titleDirtyRef.current = false;
          titleRef.current = result.value.title;
          setTitle(result.value.title);
        }
        if (patch.ownerLabel !== undefined && ownerRef.current === capturedOwner) {
          ownerDirtyRef.current = false;
          const normalized = result.value.ownerLabel ?? "";
          ownerRef.current = normalized;
          setOwner(normalized);
        }
        setFailureState("saved");
        setConflictPatch(null);
        if (titleDirtyRef.current || ownerDirtyRef.current) {
          setTimeout(() => void enqueueFailureSave(), 0);
        }
        return true;
      } catch (value) {
        const structured = coerceFailureServiceError(value);
        if (structured?.code === "VERSION_CONFLICT") {
          try {
            await reloadDetail();
          } catch {
            // Keep the original conflict presentation.
          }
          setConflictPatch(patch);
          setFailureState("conflict");
          setFailureMessage(
            "Investigation details changed elsewhere. Your edit is preserved.",
          );
        } else {
          setFailureState("error");
          setFailureMessage(safeMessage(value));
        }
        return false;
      }
    },
    // enqueueFailureSave is intentionally reached after this callback is created.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [applyMutation, failureState, reloadDetail],
  );

  const enqueueFailureSave = useCallback(
    (explicitPatch?: FailurePatch) => {
      if (failureTimerRef.current) clearTimeout(failureTimerRef.current);
      return failureQueueRef.current.enqueue(() =>
        runFailureSave(explicitPatch),
      );
    },
    [runFailureSave],
  );

  const scheduleFailureSave = (
    field: "title" | "owner",
    value: string,
  ) => {
    if (field === "title") {
      titleRef.current = value;
      titleDirtyRef.current = value !== detailRef.current.failure.title;
      setTitle(value);
    } else {
      ownerRef.current = value;
      ownerDirtyRef.current =
        value !== (detailRef.current.failure.ownerLabel ?? "");
      setOwner(value);
    }
    setFailureState("idle");
    setFailureMessage("");
    if (failureTimerRef.current) clearTimeout(failureTimerRef.current);
    failureTimerRef.current = setTimeout(
      () => void enqueueFailureSave(),
      700,
    );
  };

  const changeStatus = (status: FailureStatus) => {
    if (status === detailRef.current.failure.status) return;
    void enqueueFailureSave().then((saved) => {
      if (saved) return enqueueFailureSave({ status });
      return false;
    });
  };

  const useLatestFailure = () => {
    const latest = detailRef.current.failure;
    titleRef.current = latest.title;
    ownerRef.current = latest.ownerLabel ?? "";
    titleDirtyRef.current = false;
    ownerDirtyRef.current = false;
    setTitle(latest.title);
    setOwner(latest.ownerLabel ?? "");
    setConflictPatch(null);
    setFailureState("idle");
    setFailureMessage("");
  };

  const retryFailureConflict = () => {
    const patch = conflictPatch;
    setConflictPatch(null);
    setFailureState("idle");
    if (patch) void enqueueFailureSave(patch);
  };

  const registerFlusher = useCallback(
    (key: string, flusher: () => Promise<boolean>) => {
      artifactFlushersRef.current.set(key, flusher);
      return () => artifactFlushersRef.current.delete(key);
    },
    [],
  );

  const flushAll = useCallback(async (): Promise<boolean> => {
    const failureSaved = await enqueueFailureSave();
    if (!failureSaved) return false;
    for (const flush of artifactFlushersRef.current.values()) {
      if (!(await flush())) return false;
    }
    return true;
  }, [enqueueFailureSave]);

  useEffect(() => {
    registerBeforeLeave(flushAll);
    return () => registerBeforeLeave(null);
  }, [flushAll, registerBeforeLeave]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let closing = false;
    const window = getCurrentWindow();
    void window.onCloseRequested(async (event) => {
      if (closing) return;
      event.preventDefault();
      if (await flushAll()) {
        closing = true;
        await window.close();
      }
    }).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, [flushAll]);

  useEffect(
    () => () => {
      if (failureTimerRef.current) clearTimeout(failureTimerRef.current);
    },
    [],
  );

  const handleArtifactMutation = useCallback(
    (
      resource: Exclude<NotebookResource, "failure">,
      result: FailureMutationResult<Artifact>,
    ) => applyMutation(resource, result),
    [applyMutation],
  );

  const handleArtifactDelete = useCallback(
    (
      resource: Exclude<NotebookResource, "failure">,
      id: string,
      result: FailureMutationResult<DeleteFailureResult>,
    ) => {
      if (!result.activity) return;
      const next = removeNotebookArtifact(
        detailRef.current,
        resource,
        id,
        result.activity,
      );
      if (!next) {
        void reloadDetail();
        return;
      }
      commitDetail(next);
    },
    [commitDetail, reloadDetail],
  );

  const current = (
    <div className="space-y-8">
      <section aria-labelledby="investigation-details-heading">
        <div className="mb-3">
          <h2
            id="investigation-details-heading"
            className="text-sm font-semibold text-fg"
          >
            Investigation Details
          </h2>
          <p className="mt-1 text-xs text-muted-foreground">
            Shared Failure fields autosave after a short pause.
          </p>
        </div>
        <div className="grid gap-4 border border-border bg-panel p-4 sm:grid-cols-2">
          <label className="sm:col-span-2">
            <span className="mb-1.5 block text-xs font-medium text-fg">
              Title
            </span>
            <input
              value={title}
              maxLength={200}
              onChange={(event) =>
                scheduleFailureSave("title", event.currentTarget.value)
              }
              onBlur={() => void enqueueFailureSave()}
              className="h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus:border-primary"
            />
          </label>
          <label>
            <span className="mb-1.5 block text-xs font-medium text-fg">
              Owner
            </span>
            <input
              value={owner}
              maxLength={120}
              placeholder="Unassigned"
              onChange={(event) =>
                scheduleFailureSave("owner", event.currentTarget.value)
              }
              onBlur={() => void enqueueFailureSave()}
              className="h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus:border-primary"
            />
          </label>
          <label>
            <span className="mb-1.5 block text-xs font-medium text-fg">
              Status
            </span>
            <select
              value={detail.failure.status}
              onChange={(event) =>
                changeStatus(event.currentTarget.value as FailureStatus)
              }
              className="h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus:border-primary"
            >
              {allowedFailureStatuses(detail.failure.status).map((status) => (
                <option key={status} value={status}>
                  {status.replace(/^./, (letter) => letter.toUpperCase())}
                </option>
              ))}
            </select>
          </label>
          <div>
            <span className="mb-1.5 block text-xs font-medium text-fg">
              Outcome contract
            </span>
            <div className="flex h-9 items-center rounded border border-border bg-bg px-3 text-sm text-muted-foreground">
              Not defined
            </div>
          </div>
          <div className="flex items-end">
            <span
              role="status"
              aria-live="polite"
              className="text-xs text-muted-foreground"
            >
              {stateLabel(failureState)}
            </span>
          </div>
          {failureMessage ? (
            <div
              className="sm:col-span-2 text-xs text-danger-fg"
              role="alert"
            >
              <p>{failureMessage}</p>
              <div className="mt-2 flex gap-2">
                {failureState === "conflict" ? (
                  <>
                    <Button size="sm" onClick={useLatestFailure}>
                      Use latest
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={retryFailureConflict}
                    >
                      Save my edit
                    </Button>
                  </>
                ) : (
                  <>
                    {failureState === "error" ? (
                      <Button
                        size="sm"
                        onClick={() => void enqueueFailureSave()}
                      >
                        Retry
                      </Button>
                    ) : null}
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={useLatestFailure}
                    >
                      Revert
                    </Button>
                  </>
                )}
              </div>
            </div>
          ) : null}
        </div>
      </section>

      <FailureArtifactSection
        kind="note"
        failureId={detail.failure.id}
        items={detail.notes}
        onMutation={handleArtifactMutation}
        onDelete={handleArtifactDelete}
        reloadDetail={reloadDetail}
        registerFlusher={registerFlusher}
      />
      <FailureArtifactSection
        kind="hypothesis"
        failureId={detail.failure.id}
        items={detail.hypotheses}
        onMutation={handleArtifactMutation}
        onDelete={handleArtifactDelete}
        reloadDetail={reloadDetail}
        registerFlusher={registerFlusher}
      />
      <FailureArtifactSection
        kind="experimentPlan"
        failureId={detail.failure.id}
        items={detail.experimentPlans}
        onMutation={handleArtifactMutation}
        onDelete={handleArtifactDelete}
        reloadDetail={reloadDetail}
        registerFlusher={registerFlusher}
      />
    </div>
  );

  return (
    <div
      ref={containerRef}
      className="min-h-0 flex-1 overflow-y-auto bg-bg"
    >
      {compact ? (
        <div
          className="sticky top-0 z-10 flex border-b border-border bg-panel p-2"
          role="tablist"
          aria-label="Notebook panes"
        >
          {(["current", "activity"] as const).map((value) => (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={pane === value}
              onClick={() => setPane(value)}
              className={`flex-1 rounded px-3 py-2 text-xs font-medium ${
                pane === value
                  ? "bg-surface-active text-fg"
                  : "text-muted-foreground"
              }`}
            >
              {value === "current" ? "Current" : "Activity"}
            </button>
          ))}
        </div>
      ) : null}
      <div
        className={
          compact
            ? "p-4"
            : "grid min-h-full grid-cols-[minmax(0,1fr)_minmax(20rem,0.78fr)] gap-5 p-5"
        }
      >
        {!compact || pane === "current" ? <div>{current}</div> : null}
        {!compact || pane === "activity" ? (
          <div className="min-w-0">
            <FailureActivity activity={detail.activity} />
          </div>
        ) : null}
      </div>
    </div>
  );
}
