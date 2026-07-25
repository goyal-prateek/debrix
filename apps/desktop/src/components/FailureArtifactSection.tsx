import * as Dialog from "@radix-ui/react-dialog";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  createSerializedAutosaveQueue,
  shouldCloseArtifactDraftAfterSave,
  sortArtifactsNewestFirst,
  type ArtifactDraftSaveTrigger,
  type NotebookResource,
} from "../lib/failureNotebook";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type {
  DeleteFailureResult,
  FailureDetail,
  FailureExperimentPlan,
  FailureHypothesis,
  FailureMutationResult,
  FailureNote,
} from "../lib/types";
import { Button } from "./ui/Button";
import { FailureMarkdown } from "./FailureMarkdown";

type Artifact = FailureNote | FailureHypothesis | FailureExperimentPlan;
type Kind = "note" | "hypothesis" | "experimentPlan";
type SaveState =
  "idle" | "saving" | "saved" | "validation" | "error" | "conflict";

type Config = {
  kind: Kind;
  heading: string;
  singular: string;
  description: string;
  placeholder: string;
  resource: Exclude<NotebookResource, "failure">;
  createCommand: string;
  updateCommand: string;
  deleteCommand: string;
  valueKey: "body" | "statement" | "description";
  idKey: "noteId" | "hypothesisId" | "planId";
};

const CONFIGS: Record<Kind, Config> = {
  note: {
    kind: "note",
    heading: "Notes",
    singular: "note",
    description: "What is known or unresolved.",
    placeholder: "Record context, observations, or open questions…",
    resource: "notes",
    createCommand: "create_failure_note",
    updateCommand: "update_failure_note",
    deleteCommand: "delete_failure_note",
    valueKey: "body",
    idKey: "noteId",
  },
  hypothesis: {
    kind: "hypothesis",
    heading: "Hypotheses",
    singular: "hypothesis",
    description: "What may explain the failure.",
    placeholder: "State a falsifiable hypothesis…",
    resource: "hypotheses",
    createCommand: "create_failure_hypothesis",
    updateCommand: "update_failure_hypothesis",
    deleteCommand: "delete_failure_hypothesis",
    valueKey: "statement",
    idKey: "hypothesisId",
  },
  experimentPlan: {
    kind: "experimentPlan",
    heading: "Experiment Plans",
    singular: "experiment plan",
    description: "What to try next and what evidence to collect.",
    placeholder: "Describe the experiment and expected signal…",
    resource: "experimentPlans",
    createCommand: "create_failure_experiment_plan",
    updateCommand: "update_failure_experiment_plan",
    deleteCommand: "delete_failure_experiment_plan",
    valueKey: "description",
    idKey: "planId",
  },
};

type Props = {
  kind: Kind;
  failureId: string;
  items: Artifact[];
  onMutation: (
    resource: Exclude<NotebookResource, "failure">,
    result: FailureMutationResult<Artifact>,
  ) => void;
  onDelete: (
    resource: Exclude<NotebookResource, "failure">,
    id: string,
    result: FailureMutationResult<DeleteFailureResult>,
  ) => void;
  reloadDetail: () => Promise<FailureDetail>;
  registerFlusher: (key: string, flusher: () => Promise<boolean>) => () => void;
};

function artifactText(item: Artifact): string {
  if ("body" in item) return item.body;
  if ("statement" in item) return item.statement;
  return item.description;
}

function safeMessage(value: unknown): string {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured).message
    : presentUnknownFailureError().message;
}

function statusLabel(state: SaveState): string {
  if (state === "saving") return "Saving…";
  if (state === "saved") return "Saved";
  if (state === "conflict") return "Conflict";
  if (state === "validation") return "Validation error";
  if (state === "error") return "Retry needed";
  return "";
}

type EditorProps = {
  item: Artifact;
  config: Config;
  failureId: string;
  onMutation: Props["onMutation"];
  onDelete: Props["onDelete"];
  reloadDetail: Props["reloadDetail"];
  registerFlusher: Props["registerFlusher"];
};

function ArtifactEditor({
  item,
  config,
  failureId,
  onMutation,
  onDelete,
  reloadDetail,
  registerFlusher,
}: EditorProps) {
  const [draft, setDraft] = useState(() => artifactText(item));
  const [state, setState] = useState<SaveState>("idle");
  const [message, setMessage] = useState("");
  const [preview, setPreview] = useState(true);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const draftRef = useRef(draft);
  const itemRef = useRef(item);
  const dirtyRef = useRef(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queueRef = useRef(createSerializedAutosaveQueue());

  useEffect(() => {
    itemRef.current = item;
    if (!dirtyRef.current && state !== "conflict") {
      const next = artifactText(item);
      draftRef.current = next;
      setDraft(next);
    }
  }, [item, state]);

  const runSave = useCallback(async (): Promise<boolean> => {
    if (!dirtyRef.current) return state !== "error" && state !== "validation";
    const captured = draftRef.current;
    if (!captured.trim()) {
      setState("validation");
      setMessage(
        `An existing ${config.singular} cannot be empty. Delete it explicitly instead.`,
      );
      return false;
    }
    if (Array.from(captured).length > 50_000) {
      setState("validation");
      setMessage(`${config.heading} are limited to 50,000 characters.`);
      return false;
    }
    setState("saving");
    setMessage("");
    const current = itemRef.current;
    try {
      const input = {
        failureId,
        [config.idKey]: current.id,
        expectedVersion: current.version,
        [config.valueKey]: captured,
      };
      const result = await invoke<FailureMutationResult<Artifact>>(
        config.updateCommand,
        { input },
      );
      itemRef.current = result.value;
      onMutation(config.resource, result);
      if (draftRef.current === captured) {
        dirtyRef.current = false;
        setState("saved");
      } else {
        setState("saving");
        setTimeout(() => void enqueueSave(), 0);
      }
      return true;
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      if (structured?.code === "VERSION_CONFLICT") {
        try {
          const latest = await reloadDetail();
          const collection = latest[config.resource] as Artifact[];
          const newest = collection.find((entry) => entry.id === current.id);
          if (newest) itemRef.current = newest;
        } catch {
          // The original, structured conflict remains the useful state.
        }
        setState("conflict");
        setMessage(
          "This record changed elsewhere. Your local edit is preserved.",
        );
      } else {
        setState("error");
        setMessage(safeMessage(value));
      }
      return false;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [config, failureId, onMutation, reloadDetail, state]);

  const enqueueSave = useCallback(() => {
    if (timerRef.current) clearTimeout(timerRef.current);
    return queueRef.current.enqueue(runSave);
  }, [runSave]);

  useEffect(
    () => registerFlusher(`${config.resource}:${item.id}`, enqueueSave),
    [config.resource, enqueueSave, item.id, registerFlusher],
  );

  useEffect(
    () => () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    },
    [],
  );

  const schedule = (value: string) => {
    draftRef.current = value;
    setDraft(value);
    dirtyRef.current = value !== artifactText(itemRef.current);
    setState(value.trim() ? "idle" : "validation");
    setMessage(
      value.trim()
        ? ""
        : `An existing ${config.singular} cannot be empty. Delete it explicitly instead.`,
    );
    if (timerRef.current) clearTimeout(timerRef.current);
    if (value.trim()) {
      timerRef.current = setTimeout(() => void enqueueSave(), 700);
    }
  };

  const revert = () => {
    const latest = artifactText(itemRef.current);
    draftRef.current = latest;
    dirtyRef.current = false;
    setDraft(latest);
    setState("idle");
    setMessage("");
  };

  const confirmDelete = async () => {
    setState("saving");
    try {
      const result = await invoke<FailureMutationResult<DeleteFailureResult>>(
        config.deleteCommand,
        {
          input: {
            failureId,
            artifactId: itemRef.current.id,
            expectedVersion: itemRef.current.version,
          },
        },
      );
      setDeleteOpen(false);
      onDelete(config.resource, itemRef.current.id, result);
    } catch (value) {
      setDeleteOpen(false);
      setState("error");
      setMessage(safeMessage(value));
    }
  };

  return (
    <article className="border border-border bg-panel p-3">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <span className="font-mono text-[10px] text-muted-foreground">
          {item.id}
        </span>
        <div className="flex items-center gap-1.5">
          <span
            className="text-[11px] text-muted-foreground"
            role="status"
            aria-live="polite"
          >
            {statusLabel(state)}
          </span>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setPreview((value) => !value)}
          >
            {preview ? "Edit" : "Preview"}
          </Button>
          <Button
            size="icon"
            variant="ghost"
            aria-label={`Delete ${config.singular}`}
            onClick={() => setDeleteOpen(true)}
          >
            <Trash2 size={14} aria-hidden />
          </Button>
        </div>
      </div>
      {preview ? (
        <FailureMarkdown source={draft} />
      ) : (
        <textarea
          value={draft}
          onChange={(event) => schedule(event.currentTarget.value)}
          onBlur={() => void enqueueSave()}
          rows={5}
          aria-label={`Edit ${config.singular}`}
          className="w-full resize-y rounded border border-border-strong bg-control px-3 py-2 text-sm leading-6 text-fg outline-none focus:border-primary"
        />
      )}
      {message ? (
        <div className="mt-2 text-xs text-danger-fg" role="alert">
          <p>{message}</p>
          <div className="mt-2 flex gap-2">
            {state === "conflict" ? (
              <>
                <Button size="sm" onClick={revert}>
                  Use latest
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setState("idle");
                    void enqueueSave();
                  }}
                >
                  Save my edit
                </Button>
              </>
            ) : (
              <>
                {state === "error" ? (
                  <Button size="sm" onClick={() => void enqueueSave()}>
                    Retry
                  </Button>
                ) : null}
                <Button size="sm" variant="ghost" onClick={revert}>
                  Revert
                </Button>
              </>
            )}
          </div>
        </div>
      ) : null}

      <Dialog.Root open={deleteOpen} onOpenChange={setDeleteOpen}>
        <Dialog.Portal>
          <Dialog.Overlay className="fixed inset-0 z-[var(--z-modal)] bg-overlay" />
          <Dialog.Content className="fixed left-1/2 top-1/2 z-[calc(var(--z-modal)+1)] w-[min(28rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 border border-border bg-panel p-5 shadow-high outline-none">
            <div className="flex items-start justify-between gap-3">
              <div>
                <Dialog.Title className="text-base font-semibold text-fg">
                  Delete this {config.singular}?
                </Dialog.Title>
                <Dialog.Description className="mt-2 text-sm leading-6 text-muted-foreground">
                  It will disappear from the current notebook. Its full value
                  remains preserved in Activity.
                </Dialog.Description>
              </div>
              <Dialog.Close asChild>
                <Button size="icon" variant="ghost" aria-label="Close">
                  <X size={15} aria-hidden />
                </Button>
              </Dialog.Close>
            </div>
            <div className="mt-5 flex justify-end gap-2">
              <Dialog.Close asChild>
                <Button size="sm">Cancel</Button>
              </Dialog.Close>
              <Button
                size="sm"
                variant="danger"
                onClick={() => void confirmDelete()}
              >
                Delete
              </Button>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </article>
  );
}

export function FailureArtifactSection({
  kind,
  failureId,
  items,
  onMutation,
  onDelete,
  reloadDetail,
  registerFlusher,
}: Props) {
  const config = CONFIGS[kind];
  const ordered = useMemo(() => sortArtifactsNewestFirst(items), [items]);
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState("");
  const [state, setState] = useState<SaveState>("idle");
  const [message, setMessage] = useState("");
  const [draftItem, setDraftItem] = useState<Artifact | null>(null);
  const draftRef = useRef("");
  const draftItemRef = useRef<Artifact | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queueRef = useRef(createSerializedAutosaveQueue());

  const resetDraftEditor = useCallback(() => {
    draftRef.current = "";
    draftItemRef.current = null;
    setDraft("");
    setDraftItem(null);
    setAdding(false);
    setState("idle");
    setMessage("");
  }, []);

  const runDraftSave = useCallback(async (): Promise<boolean> => {
    const captured = draftRef.current;
    if (!captured.trim()) {
      if (!draftItemRef.current) return true;
      setState("validation");
      setMessage(
        `An existing ${config.singular} cannot be empty. Delete it explicitly instead.`,
      );
      return false;
    }
    if (Array.from(captured).length > 50_000) {
      setState("validation");
      setMessage(`${config.heading} are limited to 50,000 characters.`);
      return false;
    }
    setState("saving");
    setMessage("");
    try {
      const current = draftItemRef.current;
      let result = current
        ? await invoke<FailureMutationResult<Artifact>>(config.updateCommand, {
            input: {
              failureId,
              [config.idKey]: current.id,
              expectedVersion: current.version,
              [config.valueKey]: captured,
            },
          })
        : await invoke<FailureMutationResult<Artifact>>(config.createCommand, {
            input: {
              failureId,
              [config.valueKey]: captured,
            },
          });
      draftItemRef.current = result.value;
      setDraftItem(result.value);
      onMutation(config.resource, result);
      let persisted = captured;
      while (draftRef.current !== persisted && draftRef.current.trim()) {
        persisted = draftRef.current;
        if (Array.from(persisted).length > 50_000) {
          setState("validation");
          setMessage(`${config.heading} are limited to 50,000 characters.`);
          return false;
        }
        result = await invoke<FailureMutationResult<Artifact>>(
          config.updateCommand,
          {
            input: {
              failureId,
              [config.idKey]: result.value.id,
              expectedVersion: result.value.version,
              [config.valueKey]: persisted,
            },
          },
        );
        draftItemRef.current = result.value;
        setDraftItem(result.value);
        onMutation(config.resource, result);
      }
      if (!draftRef.current.trim()) {
        setState("validation");
        setMessage(
          `An existing ${config.singular} cannot be empty. Delete it explicitly instead.`,
        );
        return false;
      }
      setState("saved");
      return true;
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      if (structured?.code === "VERSION_CONFLICT") {
        try {
          const latest = await reloadDetail();
          const currentId = draftItemRef.current?.id;
          const collection = latest[config.resource] as Artifact[];
          const newest = collection.find((entry) => entry.id === currentId);
          if (newest) {
            draftItemRef.current = newest;
            setDraftItem(newest);
          }
        } catch {
          // Preserve the original structured conflict and the local draft.
        }
        setState("conflict");
        setMessage(
          "This record changed elsewhere. Your local edit is preserved.",
        );
      } else {
        setState("error");
        setMessage(safeMessage(value));
      }
      return false;
    }
  }, [config, failureId, onMutation, reloadDetail]);

  const enqueueDraftSave = useCallback(
    (trigger: ArtifactDraftSaveTrigger = "autosave") => {
      if (timerRef.current) clearTimeout(timerRef.current);
      return queueRef.current.enqueue(async () => {
        const saved = await runDraftSave();
        if (
          saved &&
          shouldCloseArtifactDraftAfterSave({
            trigger,
            hasPersistedArtifact: draftItemRef.current !== null,
            hasText: Boolean(draftRef.current.trim()),
          })
        ) {
          resetDraftEditor();
        }
        return saved;
      });
    },
    [resetDraftEditor, runDraftSave],
  );

  useEffect(
    () =>
      registerFlusher(`${config.resource}:new`, () =>
        enqueueDraftSave("flush"),
      ),
    [config.resource, enqueueDraftSave, registerFlusher],
  );

  useEffect(
    () => () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    },
    [],
  );

  const revertDraft = () => {
    const current = draftItemRef.current;
    if (!current) {
      resetDraftEditor();
      return;
    }
    const latest = artifactText(current);
    draftRef.current = latest;
    setDraft(latest);
    setState("idle");
    setMessage("");
  };

  const visibleItems = draftItem
    ? ordered.filter((item) => item.id !== draftItem.id)
    : ordered;

  return (
    <section aria-labelledby={`${config.resource}-heading`}>
      <div className="mb-3 flex items-start justify-between gap-3">
        <div>
          <h2
            id={`${config.resource}-heading`}
            className="text-sm font-semibold text-fg"
          >
            {config.heading}
          </h2>
          <p className="mt-1 text-xs text-muted-foreground">
            {config.description}
          </p>
        </div>
        <Button size="sm" onClick={() => setAdding(true)} disabled={adding}>
          <Plus size={14} aria-hidden />
          Add
        </Button>
      </div>
      {adding ? (
        <div className="mb-3 border border-border bg-panel p-3">
          <textarea
            autoFocus
            value={draft}
            placeholder={config.placeholder}
            rows={5}
            aria-label={`New ${config.singular}`}
            onChange={(event) => {
              const value = event.currentTarget.value;
              draftRef.current = value;
              setDraft(value);
              const invalidPersistedDraft =
                draftItemRef.current !== null && !value.trim();
              setState(invalidPersistedDraft ? "validation" : "idle");
              setMessage(
                invalidPersistedDraft
                  ? `An existing ${config.singular} cannot be empty. Delete it explicitly instead.`
                  : "",
              );
              if (timerRef.current) clearTimeout(timerRef.current);
              if (value.trim()) {
                timerRef.current = setTimeout(
                  () => void enqueueDraftSave("autosave"),
                  700,
                );
              }
            }}
            onBlur={() => void enqueueDraftSave("blur")}
            className="w-full resize-y rounded border border-border-strong bg-control px-3 py-2 text-sm leading-6 text-fg outline-none focus:border-primary"
          />
          <div className="mt-2 flex items-center justify-between gap-2">
            <span
              className="text-[11px] text-muted-foreground"
              role="status"
              aria-live="polite"
            >
              {statusLabel(state)}
            </span>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                void enqueueDraftSave("finish");
              }}
            >
              {draftRef.current.trim() || draftItemRef.current
                ? "Done"
                : "Cancel"}
            </Button>
          </div>
          {message ? (
            <div className="mt-2 text-xs text-danger-fg" role="alert">
              <p>{message}</p>
              <div className="mt-2 flex gap-2">
                {state === "conflict" ? (
                  <>
                    <Button size="sm" onClick={revertDraft}>
                      Use latest
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        setState("idle");
                        void enqueueDraftSave("autosave");
                      }}
                    >
                      Save my edit
                    </Button>
                  </>
                ) : (
                  <>
                    {state === "error" ? (
                      <Button
                        size="sm"
                        onClick={() => void enqueueDraftSave("autosave")}
                      >
                        Retry
                      </Button>
                    ) : null}
                    <Button size="sm" variant="ghost" onClick={revertDraft}>
                      Revert
                    </Button>
                  </>
                )}
              </div>
            </div>
          ) : null}
        </div>
      ) : null}
      {visibleItems.length ? (
        <div className="space-y-3">
          {visibleItems.map((item) => (
            <ArtifactEditor
              key={item.id}
              item={item}
              config={config}
              failureId={failureId}
              onMutation={onMutation}
              onDelete={onDelete}
              reloadDetail={reloadDetail}
              registerFlusher={registerFlusher}
            />
          ))}
        </div>
      ) : !adding ? (
        <div className="border border-dashed border-border px-3 py-6 text-center text-xs text-muted-foreground">
          No {config.heading.toLowerCase()} yet.
        </div>
      ) : null}
    </section>
  );
}
