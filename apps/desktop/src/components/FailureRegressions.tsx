import { invoke } from "@tauri-apps/api/core";
import {
  Archive,
  History,
  PencilLine,
  Play,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { regressionRecurrenceCopy } from "../lib/failureVerification";
import { regressionStatePresentation } from "../lib/failureStatePresentation";
import { captureProductEvent } from "../lib/productAnalytics";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type {
  ExternalExecutionOwner,
  FailureRegressionDetail,
  FixedProof,
  RegressionId,
  RegressionLaunch,
  RegressionRecipeInput,
  RegressionRecipeRevision,
  RegressionRecurrenceState,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { FailureStateSummary } from "./FailureStateSummary";

type Props = {
  fixedProof: FixedProof | null;
  regressions: FailureRegressionDetail[];
  activeVerification: boolean;
  defaults?: Partial<Draft>;
  disabled?: boolean;
  onChanged: () => Promise<void>;
  onStarted: (launch: RegressionLaunch) => Promise<void>;
};

type Draft = {
  name: string;
  instructions: string;
  entrypointRef: string;
  executionOwner: ExternalExecutionOwner;
};

const inputClass =
  "h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
const textareaClass =
  "min-h-24 w-full resize-y rounded border border-border-strong bg-control px-3 py-2 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

class LocalRegressionError extends Error {}

function safeMessage(value: unknown): string {
  if (value instanceof LocalRegressionError) return value.message;
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured).message
    : presentUnknownFailureError().message;
}

function label(value: string): string {
  return value
    .replace(/_/g, " ")
    .replace(/^./, (letter) => letter.toUpperCase());
}

function formatDate(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.valueOf()) ? value : date.toLocaleString();
}

function emptyDraft(defaults: Partial<Draft> = {}): Draft {
  return {
    name: defaults.name ?? "",
    instructions: defaults.instructions ?? "",
    entrypointRef: defaults.entrypointRef ?? "",
    executionOwner: defaults.executionOwner ?? "coding_agent",
  };
}

function draftFromRecipe(recipe: RegressionRecipeRevision): Draft {
  return {
    name: recipe.name,
    instructions: recipe.instructions,
    entrypointRef: recipe.entrypointRef ?? "",
    executionOwner: recipe.executionOwner,
  };
}

function recipeInput(draft: Draft): RegressionRecipeInput {
  const name = draft.name.trim();
  const instructions = draft.instructions.trim();
  const entrypointRef = draft.entrypointRef.trim();
  if (!name) throw new LocalRegressionError("Add a regression name.");
  if (!instructions) {
    throw new LocalRegressionError(
      "Add the project-owned instructions your user or coding agent will follow.",
    );
  }
  return {
    name,
    instructions,
    entrypointRef: entrypointRef || null,
    executionOwner: draft.executionOwner,
    provenance: { source: "desktop" },
  };
}

function currentRecipe(detail: FailureRegressionDetail) {
  return (
    detail.regression.recipes.find(
      (recipe) => recipe.revision === detail.regression.currentRecipeRevision,
    ) ?? detail.regression.recipes[detail.regression.recipes.length - 1]
  );
}

function recurrenceTone(
  state: RegressionRecurrenceState,
): "neutral" | "live" | "failed" | "warning" | "verified" {
  switch (state) {
    case "armed":
    case "bound":
    case "awaiting_result":
      return "live";
    case "passed":
      return "verified";
    case "recurrence_detected":
      return "failed";
    case "inconclusive":
    case "cancelled":
    case "control_failed":
    case "failed_historical":
      return "warning";
    case "not_run":
      return "neutral";
  }
}

export function FailureRegressions({
  fixedProof,
  regressions,
  activeVerification,
  defaults,
  disabled = false,
  onChanged,
  onStarted,
}: Props) {
  const [createDraft, setCreateDraft] = useState<Draft>(() =>
    emptyDraft(defaults),
  );
  const [editingId, setEditingId] = useState<RegressionId | null>(null);
  const [editDraft, setEditDraft] = useState<Draft>(emptyDraft);
  const [archiveConfirmId, setArchiveConfirmId] = useState<RegressionId | null>(
    null,
  );
  const [busyKey, setBusyKey] = useState("");
  const [message, setMessage] = useState("");
  const [messageTone, setMessageTone] = useState<"info" | "failure">("info");

  const fixedProofRegression = useMemo(
    () =>
      fixedProof
        ? (regressions.find(
            (detail) =>
              detail.regression.sourceAttemptId === fixedProof.attemptId,
          ) ?? null)
        : null,
    [fixedProof, regressions],
  );

  useEffect(() => {
    setCreateDraft(emptyDraft(defaults));
    setEditingId(null);
    setEditDraft(emptyDraft());
    setArchiveConfirmId(null);
    setMessage("");
  }, [
    defaults?.entrypointRef,
    defaults?.executionOwner,
    defaults?.instructions,
    defaults?.name,
    fixedProof?.id,
  ]);

  const run = async (key: string, operation: () => Promise<void>) => {
    setBusyKey(key);
    setMessage("");
    setMessageTone("info");
    try {
      await operation();
    } catch (value) {
      setMessage(safeMessage(value));
      setMessageTone("failure");
    } finally {
      setBusyKey("");
    }
  };

  const generate = () => {
    if (!fixedProof) return;
    void run("generate", async () => {
      await invoke<FailureRegressionDetail>("generate_failure_regression", {
        input: {
          sourceAttemptId: fixedProof.attemptId,
          recipe: recipeInput(createDraft),
        },
      });
      await onChanged();
      setMessage(
        "Regression generated from the immutable passing fix evidence.",
      );
    });
  };

  const beginEdit = (detail: FailureRegressionDetail) => {
    const recipe = currentRecipe(detail);
    if (!recipe) return;
    setEditingId(detail.regression.id);
    setEditDraft(draftFromRecipe(recipe));
    setArchiveConfirmId(null);
    setMessage("");
  };

  const revise = (detail: FailureRegressionDetail) => {
    void run(`revise:${detail.regression.id}`, async () => {
      await invoke<FailureRegressionDetail>(
        "revise_failure_regression_recipe",
        {
          input: {
            regressionId: detail.regression.id,
            expectedVersion: detail.regression.version,
            recipe: recipeInput(editDraft),
          },
        },
      );
      setEditingId(null);
      await onChanged();
      setMessage("A new immutable recipe revision was created.");
    });
  };

  const archive = (detail: FailureRegressionDetail) => {
    void run(`archive:${detail.regression.id}`, async () => {
      await invoke<FailureRegressionDetail>("archive_failure_regression", {
        input: {
          regressionId: detail.regression.id,
          expectedVersion: detail.regression.version,
        },
      });
      setArchiveConfirmId(null);
      setEditingId(null);
      await onChanged();
      setMessage(
        "Regression archived. Its recipe and rerun history remain available.",
      );
    });
  };

  const start = (detail: FailureRegressionDetail) => {
    void run(`start:${detail.regression.id}`, async () => {
      const next = await invoke<RegressionLaunch>(
        "start_failure_regression_rerun",
        {
          input: {
            regressionId: detail.regression.id,
            expectedVersion: detail.regression.version,
          },
        },
      );
      await onStarted(next);
      void captureProductEvent({
        event: "REGRESSION_STARTED",
        route: "FAILURES",
      }).catch(() => undefined);
      setMessage(
        "One-time regression bindings created. Invoke the stored recipe in your own terminal or coding agent.",
      );
    });
  };

  return (
    <article
      className="border border-border bg-panel p-4"
      aria-labelledby="regressions-heading"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <RefreshCw size={14} aria-hidden className="text-verify" />
            <h3
              id="regressions-heading"
              tabIndex={-1}
              className="text-xs font-semibold text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
            >
              Regression recipes
            </h3>
          </div>
          <p className="mt-1 max-w-3xl text-[11px] leading-5 text-muted-foreground">
            Turn passing fix evidence into a repeatable, project-owned recipe.
            Debrix stores and audits it; your user or coding agent runs it.
          </p>
        </div>
        <Badge tone={regressions.length > 0 ? "recorded" : "neutral"}>
          {regressions.length} {regressions.length === 1 ? "recipe" : "recipes"}
        </Badge>
      </div>

      {message ? (
        <div className="mt-3">
          <StatusBanner tone={messageTone}>{message}</StatusBanner>
        </div>
      ) : null}
      <p className="sr-only" role="status" aria-live="polite">
        {busyKey ? "Updating regression" : message}
      </p>

      {!fixedProof ? (
        <p className="mt-3 text-xs text-muted-foreground">
          A regression can be generated only after a current-compatible
          verification pass creates Fixed proof.
        </p>
      ) : !fixedProofRegression ? (
        <section
          className="mt-3 border border-border bg-bg p-3"
          aria-labelledby="generate-regression-heading"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <h4
                id="generate-regression-heading"
                className="text-xs font-semibold text-fg"
              >
                Generate from the latest Fixed proof
              </h4>
              <p className="mt-1 font-mono text-[11px] text-muted-foreground">
                {fixedProof.id} · attempt {fixedProof.attemptId}
              </p>
            </div>
            <Badge tone="verified">Eligible passing evidence</Badge>
          </div>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Recipe name
              </span>
              <input
                className={inputClass}
                value={createDraft.name}
                maxLength={500}
                disabled={disabled || Boolean(busyKey)}
                placeholder="Destination list remains populated"
                onChange={(event) => {
                  const { value } = event.currentTarget;
                  setCreateDraft((current) => ({
                    ...current,
                    name: value,
                  }))
                }}
              />
            </label>
            <label className="sm:col-span-2">
              <span className="mb-1 block text-xs font-medium text-fg">
                Project-owned instructions
              </span>
              <textarea
                className={textareaClass}
                value={createDraft.instructions}
                maxLength={50_000}
                disabled={disabled || Boolean(busyKey)}
                placeholder="Describe how the user or coding agent invokes the scenario and observes its outcome."
                onChange={(event) => {
                  const { value } = event.currentTarget;
                  setCreateDraft((current) => ({
                    ...current,
                    instructions: value,
                  }))
                }}
              />
            </label>
            <label>
              <span className="mb-1 block text-xs font-medium text-fg">
                Entrypoint reference{" "}
                <span className="font-normal text-muted-foreground">
                  (optional, opaque)
                </span>
              </span>
              <input
                className={`${inputClass} font-mono`}
                value={createDraft.entrypointRef}
                maxLength={2_000}
                disabled={disabled || Boolean(busyKey)}
                placeholder="tests/regression/destinations"
                onChange={(event) => {
                  const { value } = event.currentTarget;
                  setCreateDraft((current) => ({
                    ...current,
                    entrypointRef: value,
                  }))
                }}
              />
            </label>
            <label>
              <span className="mb-1 block text-xs font-medium text-fg">
                Executed by
              </span>
              <select
                className={inputClass}
                value={createDraft.executionOwner}
                disabled={disabled || Boolean(busyKey)}
                onChange={(event) => {
                  const executionOwner = event.currentTarget
                    .value as ExternalExecutionOwner;
                  setCreateDraft((current) => ({
                    ...current,
                    executionOwner,
                  }))
                }}
              >
                <option value="coding_agent">Coding agent</option>
                <option value="user">User</option>
              </select>
            </label>
          </div>
          <div className="mt-3 flex justify-end">
            <Button
              size="sm"
              variant="primary"
              disabled={disabled || Boolean(busyKey)}
              onClick={generate}
            >
              <ShieldCheck size={13} aria-hidden />
              {busyKey === "generate"
                ? "Generating…"
                : "Generate regression recipe"}
            </Button>
          </div>
        </section>
      ) : null}

      {regressions.length > 0 ? (
        <div className="mt-3 space-y-3">
          {regressions.map((detail) => {
            const recipe = currentRecipe(detail);
            if (!recipe) return null;
            const archived = detail.regression.status === "archived";
            const editing = editingId === detail.regression.id;
            const confirmingArchive = archiveConfirmId === detail.regression.id;
            const activeThisRegression = detail.history.some(
              ({ attempt }) =>
                attempt.status === "armed" ||
                attempt.status === "bound" ||
                attempt.status === "awaiting_result",
            );
            const history = detail.history.slice(0, 5);
            return (
              <section
                key={detail.regression.id}
                className="border border-border bg-bg p-3"
                aria-labelledby={`regression-${detail.regression.id}`}
              >
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0">
                    <h4
                      id={`regression-${detail.regression.id}`}
                      className="truncate text-xs font-semibold text-fg"
                    >
                      {recipe.name}
                    </h4>
                    <p className="mt-1 break-all font-mono text-[11px] text-muted-foreground">
                      {detail.regression.id} · recipe r
                      {detail.regression.currentRecipeRevision}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Badge tone={archived ? "neutral" : "recorded"}>
                      {label(detail.regression.status)}
                    </Badge>
                    <Badge tone={recurrenceTone(detail.recurrenceState)}>
                      {label(detail.recurrenceState)}
                    </Badge>
                  </div>
                </div>

                <div className="mt-3">
                  <FailureStateSummary
                    headingId={`regression-state-${detail.regression.id}`}
                    state={regressionStatePresentation(
                      archived ? "archived" : detail.recurrenceState,
                    )}
                  />
                </div>

                <p className="mt-2 text-xs text-fg">
                  {regressionRecurrenceCopy(detail.recurrenceState)}
                </p>
                <dl className="mt-3 grid gap-2 border border-border bg-panel p-3 text-[11px] sm:grid-cols-2">
                  <div>
                    <dt className="text-muted-foreground">Execution owner</dt>
                    <dd className="text-fg">{label(recipe.executionOwner)}</dd>
                  </div>
                  <div>
                    <dt className="text-muted-foreground">Entrypoint</dt>
                    <dd className="break-all font-mono text-fg">
                      {recipe.entrypointRef ?? "Instructions only"}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-muted-foreground">
                      Source Fixed proof
                    </dt>
                    <dd className="break-all font-mono text-fg">
                      {detail.sourceFixedProof.id}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-muted-foreground">Source result</dt>
                    <dd className="break-all font-mono text-fg">
                      {detail.sourceOutcomeResult.id}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-muted-foreground">Contract revision</dt>
                    <dd className="font-mono text-fg">
                      {detail.regression.contractRevision}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-muted-foreground">
                      Actual-change revision
                    </dt>
                    <dd className="font-mono text-fg">
                      {detail.regression.actualChangeRevision}
                    </dd>
                  </div>
                  <div className="sm:col-span-2">
                    <dt className="text-muted-foreground">
                      Project-owned instructions
                    </dt>
                    <dd className="mt-1 whitespace-pre-wrap text-fg">
                      {recipe.instructions}
                    </dd>
                  </div>
                </dl>

                {editing ? (
                  <div className="mt-3 border border-border bg-panel p-3">
                    <h5 className="text-xs font-semibold text-fg">
                      Create recipe revision r
                      {detail.regression.currentRecipeRevision + 1}
                    </h5>
                    <p className="mt-1 text-[11px] text-muted-foreground">
                      Earlier revisions remain immutable. Revision is blocked
                      while a rerun is active.
                    </p>
                    <div className="mt-3 grid gap-3 sm:grid-cols-2">
                      <label className="sm:col-span-2">
                        <span className="mb-1 block text-xs font-medium text-fg">
                          Recipe name
                        </span>
                        <input
                          className={inputClass}
                          value={editDraft.name}
                          maxLength={500}
                          disabled={disabled || Boolean(busyKey)}
                          onChange={(event) => {
                            const { value } = event.currentTarget;
                            setEditDraft((current) => ({
                              ...current,
                              name: value,
                            }))
                          }}
                        />
                      </label>
                      <label className="sm:col-span-2">
                        <span className="mb-1 block text-xs font-medium text-fg">
                          Project-owned instructions
                        </span>
                        <textarea
                          className={textareaClass}
                          value={editDraft.instructions}
                          maxLength={50_000}
                          disabled={disabled || Boolean(busyKey)}
                          onChange={(event) => {
                            const { value } = event.currentTarget;
                            setEditDraft((current) => ({
                              ...current,
                              instructions: value,
                            }))
                          }}
                        />
                      </label>
                      <label>
                        <span className="mb-1 block text-xs font-medium text-fg">
                          Entrypoint reference{" "}
                          <span className="font-normal text-muted-foreground">
                            (optional)
                          </span>
                        </span>
                        <input
                          className={`${inputClass} font-mono`}
                          value={editDraft.entrypointRef}
                          maxLength={2_000}
                          disabled={disabled || Boolean(busyKey)}
                          onChange={(event) => {
                            const { value } = event.currentTarget;
                            setEditDraft((current) => ({
                              ...current,
                              entrypointRef: value,
                            }))
                          }}
                        />
                      </label>
                      <label>
                        <span className="mb-1 block text-xs font-medium text-fg">
                          Executed by
                        </span>
                        <select
                          className={inputClass}
                          value={editDraft.executionOwner}
                          disabled={disabled || Boolean(busyKey)}
                          onChange={(event) => {
                            const executionOwner = event.currentTarget
                              .value as ExternalExecutionOwner;
                            setEditDraft((current) => ({
                              ...current,
                              executionOwner,
                            }))
                          }}
                        >
                          <option value="coding_agent">Coding agent</option>
                          <option value="user">User</option>
                        </select>
                      </label>
                    </div>
                    <div className="mt-3 flex flex-wrap justify-end gap-2">
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={Boolean(busyKey)}
                        onClick={() => setEditingId(null)}
                      >
                        Cancel
                      </Button>
                      <Button
                        size="sm"
                        variant="primary"
                        disabled={disabled || Boolean(busyKey)}
                        onClick={() => revise(detail)}
                      >
                        {busyKey === `revise:${detail.regression.id}`
                          ? "Saving…"
                          : "Save new revision"}
                      </Button>
                    </div>
                  </div>
                ) : null}

                {confirmingArchive ? (
                  <div className="mt-3">
                    <StatusBanner tone="warning">
                      <p className="font-medium">Archive is terminal in FW3.</p>
                      <p className="mt-1 text-xs">
                        New reruns and recipe revisions will be blocked.
                        Existing evidence and history remain readable.
                      </p>
                      <div className="mt-2 flex flex-wrap justify-end gap-2">
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={Boolean(busyKey)}
                          onClick={() => setArchiveConfirmId(null)}
                        >
                          Keep active
                        </Button>
                        <Button
                          size="sm"
                          variant="danger"
                          disabled={disabled || Boolean(busyKey)}
                          onClick={() => archive(detail)}
                        >
                          <Archive size={13} aria-hidden />
                          {busyKey === `archive:${detail.regression.id}`
                            ? "Archiving…"
                            : "Confirm archive"}
                        </Button>
                      </div>
                    </StatusBanner>
                  </div>
                ) : null}

                <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
                  <p className="text-[11px] text-muted-foreground">
                    Created {formatDate(detail.regression.createdAt)} ·{" "}
                    {detail.history.length}{" "}
                    {detail.history.length === 1 ? "rerun" : "reruns"}
                  </p>
                  {!archived ? (
                    <div className="flex flex-wrap gap-2">
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={
                          disabled ||
                          Boolean(busyKey) ||
                          activeThisRegression ||
                          editing
                        }
                        onClick={() => beginEdit(detail)}
                      >
                        <PencilLine size={13} aria-hidden />
                        Revise
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={
                          disabled ||
                          Boolean(busyKey) ||
                          activeThisRegression ||
                          confirmingArchive
                        }
                        onClick={() => {
                          setEditingId(null);
                          setArchiveConfirmId(detail.regression.id);
                        }}
                      >
                        <Archive size={13} aria-hidden />
                        Archive
                      </Button>
                      <Button
                        size="sm"
                        variant="primary"
                        disabled={
                          disabled ||
                          Boolean(busyKey) ||
                          activeVerification ||
                          editing ||
                          confirmingArchive
                        }
                        onClick={() => start(detail)}
                      >
                        <Play size={13} aria-hidden />
                        {busyKey === `start:${detail.regression.id}`
                          ? "Starting…"
                          : "Start rerun"}
                      </Button>
                    </div>
                  ) : null}
                </div>

                {history.length > 0 ? (
                  <details className="mt-3 border-t border-border pt-3">
                    <summary className="cursor-pointer text-xs font-medium text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring">
                      <span className="inline-flex items-center gap-2">
                        <History size={13} aria-hidden />
                        Recent immutable reruns
                      </span>
                    </summary>
                    <ol className="mt-2 space-y-2">
                      {history.map((item) => (
                        <li
                          key={item.attempt.id}
                          className="grid gap-1 border border-border bg-panel p-2 text-[11px] sm:grid-cols-[minmax(0,1fr)_auto]"
                        >
                          <div className="min-w-0">
                            <p className="truncate font-mono text-fg">
                              {item.attempt.id}
                            </p>
                            <p className="mt-1 text-muted-foreground">
                              Recipe r{item.attempt.regressionRecipeRevision} ·{" "}
                              {item.currentRecipe ? "current" : "historical"} ·{" "}
                              {formatDate(item.attempt.createdAt)}
                            </p>
                          </div>
                          <div className="flex flex-wrap items-start gap-2">
                            <Badge
                              tone={
                                item.outcomeResult?.result === "failed"
                                  ? "failed"
                                  : item.outcomeResult?.result === "passed"
                                    ? "verified"
                                    : item.outcomeResult?.result ===
                                        "inconclusive"
                                      ? "warning"
                                      : "neutral"
                              }
                            >
                              {label(
                                item.outcomeResult?.result ??
                                  item.attempt.status,
                              )}
                            </Badge>
                            {item.compatibility &&
                            item.compatibility !== "current" ? (
                              <Badge tone="warning">
                                {label(item.compatibility)}
                              </Badge>
                            ) : null}
                          </div>
                        </li>
                      ))}
                    </ol>
                    {detail.history.length > history.length ? (
                      <p className="mt-2 text-[11px] text-muted-foreground">
                        Showing the latest {history.length} of{" "}
                        {detail.history.length} reruns.
                      </p>
                    ) : null}
                  </details>
                ) : null}
              </section>
            );
          })}
        </div>
      ) : null}
    </article>
  );
}
