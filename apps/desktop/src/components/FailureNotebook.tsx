import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ChevronDown, History } from "lucide-react";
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
import { Button } from "./ui/Button";
import { FailureActivity } from "./FailureActivity";
import { FailureArtifactSection } from "./FailureArtifactSection";

type Artifact = FailureNote | FailureHypothesis | FailureExperimentPlan;
type SaveState =
  "idle" | "saving" | "saved" | "validation" | "error" | "conflict";

type Props = {
  detail: FailureDetail;
  onDetailChange: (detail: FailureDetail) => void;
  onReload: () => Promise<FailureDetail>;
  registerBeforeLeave: (guard: (() => Promise<boolean>) | null) => void;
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
  const artifactFlushersRef = useRef(new Map<string, () => Promise<boolean>>());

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
      const merged = mergeNotebookMutation(detailRef.current, resource, result);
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
        if (
          patch.ownerLabel !== undefined &&
          ownerRef.current === capturedOwner
        ) {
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

  const scheduleFailureSave = (field: "title" | "owner", value: string) => {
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
    failureTimerRef.current = setTimeout(() => void enqueueFailureSave(), 700);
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
    void window
      .onCloseRequested(async (event) => {
        if (closing) return;
        event.preventDefault();
        if (await flushAll()) {
          closing = true;
          await window.close();
        }
      })
      .then((stop) => {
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

  return (
    <div className="h-full min-h-0 overflow-x-hidden overflow-y-auto overscroll-contain bg-bg">
      <div className="mx-auto w-full max-w-3xl space-y-8 p-4 sm:p-5">
        <section
          aria-labelledby="investigation-details-heading"
          className="sticky top-0 z-10 -mx-4 -mt-4 bg-bg px-4 pt-4 sm:-mx-5 sm:-mt-5 sm:px-5 sm:pt-5"
        >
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
                {detail.failure.outcomeContractState === "not_defined"
                  ? "Not defined"
                  : detail.failure.outcomeContractState.replace(
                      /^./,
                      (letter) => letter.toUpperCase(),
                    )}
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

        <details className="group border border-border bg-panel shadow-low">
          <summary className="flex min-h-14 cursor-pointer list-none items-center justify-between gap-4 px-4 py-3 outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-primary [&::-webkit-details-marker]:hidden">
            <span className="min-w-0">
              <span className="flex items-center gap-2 text-sm font-semibold text-fg">
                <History size={15} aria-hidden />
                Activity
                <span className="rounded-full border border-border-strong bg-bg px-2 py-0.5 text-[10px] font-medium tabular-nums text-muted-foreground">
                  {detail.activity.length}
                </span>
              </span>
              <span className="mt-1 block text-xs text-muted-foreground">
                Complete, append-only investigation provenance.
              </span>
            </span>
            <ChevronDown
              size={16}
              aria-hidden
              className="shrink-0 text-muted-foreground transition-transform group-open:rotate-180"
            />
          </summary>
          <div className="border-t border-border p-4">
            <FailureActivity activity={detail.activity} showHeading={false} />
          </div>
        </details>
      </div>
    </div>
  );
}
