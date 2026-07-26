import { invoke } from "@tauri-apps/api/core";
import { Braces, CirclePause, Play, Square } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import {
  boundaryMoment,
  editableMessages,
} from "../lib/branchBoundaryUi";
import type {
  BranchAttemptStatus,
  BranchControlView,
  ControlledBranch,
  ExperimentSessionId,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { StructuredJsonEditor } from "./StructuredJsonEditor";

type Props = {
  view: BranchControlView;
  branchOverride?: ControlledBranch;
  experimentSessionId?: ExperimentSessionId;
  onChanged: () => Promise<void>;
};

const editorClass =
  "w-full resize-y rounded-md border border-input bg-control px-3 py-2 font-mono text-xs leading-5 text-fg outline-none transition-colors duration-150 focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none";

function safeError(value: unknown): FailureErrorPresentation {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
}

function statusLabel(status: BranchAttemptStatus): string {
  return {
    armed: "Armed",
    replaying: "Replaying prefix",
    waiting: "Paused at breakpoint",
    running_live: "Running Live",
    completed: "Completed",
    cancelled: "Cancelled",
    failed: "Failed",
  }[status];
}

function normalizeJson(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(normalizeJson);
  if (typeof value !== "object" || value === null) return value;
  return Object.fromEntries(
    Object.entries(value)
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([key, nested]) => [key, normalizeJson(nested)]),
  );
}

function sameJson(left: unknown, right: unknown): boolean {
  return (
    JSON.stringify(normalizeJson(left)) === JSON.stringify(normalizeJson(right))
  );
}

export function BreakpointWorkspace({
  view,
  branchOverride,
  experimentSessionId,
  onChanged,
}: Props) {
  const attempt = view.activeAttempt;
  const occurrence = view.occurrence;
  const branch =
    branchOverride ??
    (attempt
      ? view.graph.nodes.find((node) => node.branch.id === attempt.branchId)
          ?.branch
      : null);
  const rule = branch?.boundaryRules.find(
    (value) => value.id === occurrence?.boundaryRuleId,
  );
  const inputBoundary = rule?.boundaryKind === "input";
  const messageBoundary = rule?.boundaryKind === "messages";
  const modelOutputBoundary = rule?.boundaryKind === "model_output";
  const [editedJson, setEditedJson] = useState("");
  const [editedValue, setEditedValue] = useState<unknown>(null);
  const [editedMessageFields, setEditedMessageFields] = useState<string[]>([]);
  const [editedMessageValues, setEditedMessageValues] = useState<unknown[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const messageEditorRefs = useRef<(HTMLTextAreaElement | null)[]>([]);
  const recordedMessages = editableMessages(occurrence?.recordedValue);

  useEffect(() => {
    setEditedJson(
      occurrence ? JSON.stringify(occurrence.recordedValue, null, 2) : "",
    );
    setEditedValue(occurrence?.recordedValue ?? null);
    setEditedMessageFields(
      editableMessages(occurrence?.recordedValue)?.map((message) =>
        JSON.stringify(message.fields, null, 2),
      ) ?? [],
    );
    setEditedMessageValues(
      editableMessages(occurrence?.recordedValue)?.map(
        (message) => message.fields,
      ) ?? [],
    );
    setError(null);
  }, [occurrence?.id]);

  useEffect(() => {
    if (!occurrence?.validationErrors.length) return;
    if (messageBoundary) messageEditorRefs.current[0]?.focus();
    else editorRef.current?.focus();
  }, [messageBoundary, occurrence?.validationErrors]);

  const decide = useCallback(
    async (
      resolution: "recorded" | "edited" | "cancel",
      value?: unknown,
    ) => {
      if (!occurrence) return;
      setBusy(true);
      setError(null);
      try {
        await invoke(
          experimentSessionId
            ? "resolve_experiment_breakpoint"
            : "submit_controlled_branch_decision",
          {
            input: {
              occurrenceId: occurrence.id,
              resolution,
              ...(resolution === "edited" ? { value } : {}),
            },
          },
        );
      } catch (value) {
        setError(safeError(value));
      } finally {
        try {
          await onChanged();
        } catch (value) {
          setError(safeError(value));
        } finally {
          setBusy(false);
        }
      }
    },
    [experimentSessionId, occurrence, onChanged],
  );

  const continueEdited = () => {
    if (messageBoundary && recordedMessages) {
      let requestFields: unknown;
      try {
        requestFields = JSON.parse(editedJson);
      } catch {
        setError({
          title: "Model request fields are not valid JSON",
          message: "Fix the Advanced request JSON. The agent remains paused.",
          retryable: true,
        });
        editorRef.current?.focus();
        return;
      }
      if (
        typeof requestFields !== "object" ||
        requestFields === null ||
        Array.isArray(requestFields)
      ) {
        setError({
          title: "Model request must be a JSON object",
          message: "Preserve the recorded request fields and JSON types.",
          retryable: true,
        });
        editorRef.current?.focus();
        return;
      }
      const messages: Record<string, unknown>[] = [];
      for (const [index, message] of recordedMessages.entries()) {
        let fields: unknown;
        try {
          fields = JSON.parse(editedMessageFields[index] ?? "");
        } catch {
          setError({
            title: `Message ${index + 1} is not valid JSON`,
            message:
              "Fix this message object. The provider remains blocked.",
            retryable: true,
          });
          messageEditorRefs.current[index]?.focus();
          return;
        }
        if (
          typeof fields !== "object" ||
          fields === null ||
          Array.isArray(fields) ||
          "role" in fields
        ) {
          setError({
            title: `Message ${index + 1} fields must be a JSON object`,
            message:
              "Edit the structured fields only. The locked role cannot be included or changed.",
            retryable: true,
          });
          messageEditorRefs.current[index]?.focus();
          return;
        }
        messages.push({ role: message.role, ...fields });
      }
      const editedValue = {
        ...(requestFields as Record<string, unknown>),
        messages,
      };
      if (sameJson(editedValue, occurrence?.recordedValue)) {
        setError({
          title: "Edited input is unchanged",
          message:
            "Change at least one value, or invoke the recorded input instead.",
          retryable: true,
        });
        messageEditorRefs.current[0]?.focus();
        return;
      }
      void decide("edited", editedValue);
      return;
    }
    try {
      const editedValue = JSON.parse(editedJson);
      if (sameJson(editedValue, occurrence?.recordedValue)) {
        setError({
          title: "Edited input is unchanged",
          message:
            "Change at least one value, or invoke the recorded input instead.",
          retryable: true,
        });
        editorRef.current?.focus();
        return;
      }
      void decide("edited", editedValue);
    } catch {
      setError({
        title: `${
          modelOutputBoundary ? "Edited model output" : "Edited boundary"
        } is not valid JSON`,
        message: "Fix the JSON syntax. The agent remains paused.",
        retryable: true,
      });
      editorRef.current?.focus();
    }
  };

  const cancel = async () => {
    if (!attempt) return;
    if (
      attempt.status === "waiting" &&
      occurrence?.state === "waiting" &&
      !view.decision
    ) {
      await decide("cancel");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await invoke(
        experimentSessionId
          ? "cancel_experiment_session"
          : "cancel_controlled_branch_attempt",
        {
          input: experimentSessionId
            ? { sessionId: experimentSessionId }
            : {
                attemptId: attempt.id,
                expectedVersion: attempt.version,
              },
        },
      );
    } catch (value) {
      setError(safeError(value));
    } finally {
      try {
        await onChanged();
      } catch (value) {
        setError(safeError(value));
      } finally {
        setBusy(false);
      }
    }
  };

  if (!attempt) return null;
  const awaitingDecision =
    attempt.status === "waiting" &&
    occurrence?.state === "waiting" &&
    !view.decision;
  const awaitingDelivery =
    attempt.status === "waiting" &&
    occurrence?.state === "decided" &&
    Boolean(view.decision);
  const waiting = awaitingDecision || awaitingDelivery;
  const descriptor = occurrence?.descriptor ?? rule?.descriptor ?? {};

  return (
    <section
      className={
        waiting
          ? "rounded-lg border border-warning-border bg-warning-bg shadow-low"
          : "rounded-lg border border-live/40 bg-live/5 shadow-low"
      }
      aria-labelledby="breakpoint-workspace-heading"
    >
      <div className="flex flex-wrap items-start justify-between gap-3 px-4 py-3">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            {waiting ? (
              <CirclePause size={16} className="text-warning-fg" aria-hidden />
            ) : (
              <Play size={16} className="text-live" aria-hidden />
            )}
            <h2
              id="breakpoint-workspace-heading"
              tabIndex={-1}
              className="rounded-sm text-sm font-semibold text-fg outline-none focus:ring-2 focus:ring-ring"
            >
              {awaitingDelivery
                ? "Decision committed"
                : statusLabel(attempt.status)}
            </h2>
            <Badge tone={waiting ? "warning" : "live"}>
              Attempt {attempt.attemptNumber}
            </Badge>
            <span className="font-mono text-[10px] text-muted-foreground">
              prefix {attempt.prefixCursor}/{branch?.boundaryRules.length ?? "?"}
            </span>
          </div>
          <p className="mt-1 text-xs text-muted-foreground">
            <strong className="font-medium text-fg">
              {branch?.title ?? attempt.branchId}
            </strong>
            {" · "}
            {attempt.status === "armed"
              ? "Run the connected Python agent normally."
              : attempt.status === "replaying"
                ? "Debrix is returning the exact frozen prefix."
                : awaitingDecision
                  ? "The SDK operation is blocked until one valid terminal decision is committed."
                  : awaitingDelivery
                    ? "The decision is saved. Debrix is waiting for the SDK process to collect it."
                  : "The selected decision was delivered; downstream operations are Live."}
          </p>
        </div>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() => void cancel()}
        >
          <Square size={13} aria-hidden />
          Cancel run
        </Button>
      </div>

      {error ? (
        <div className="px-4 pb-3">
          <StatusBanner tone={error.retryable ? "warning" : "failure"}>
            <p className="font-medium">{error.title}</p>
            <p className="mt-1 text-xs">{error.message}</p>
          </StatusBanner>
        </div>
      ) : null}

      {awaitingDelivery ? (
        <div className="border-t border-warning-border/60 px-4 py-3">
          <StatusBanner tone="warning">
            <p className="font-medium">Waiting for the connected agent</p>
            <p className="mt-1 text-xs">
              Keep the agent process running so it can collect the committed
              decision. If that process has stopped, cancel this branch and
              start a new attempt.
            </p>
          </StatusBanner>
        </div>
      ) : null}

      {awaitingDecision && occurrence ? (
        <div className="grid gap-3 border-t border-warning-border/60 p-4 lg:grid-cols-2">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone="recorded">Recorded</Badge>
              <span className="font-mono text-[11px] text-muted-foreground">
                {rule?.operationKind} ·{" "}
                {rule?.operationServer ? `${rule.operationServer}/` : ""}
                {rule?.operationName}
              </span>
              {rule ? (
                <span className="text-[11px] text-muted-foreground">
                  {boundaryMoment(rule.boundaryKind)}
                </span>
              ) : null}
            </div>
            {messageBoundary && recordedMessages ? (
              <ol className="mt-2 space-y-2" aria-label="Recorded messages">
                {recordedMessages.map((message, index) => (
                  <li
                    key={`${message.role}-${index}`}
                    className="rounded-md border border-border bg-inset p-3"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[10px] uppercase tracking-wider text-muted-foreground">
                        Message {index + 1}
                      </span>
                      <Badge tone="recorded">{message.role} · locked</Badge>
                    </div>
                    <pre className="mt-2 max-h-44 overflow-auto font-mono text-[11px] leading-5 text-fg">
                      {JSON.stringify(message.fields, null, 2)}
                    </pre>
                  </li>
                ))}
              </ol>
            ) : (
              <pre className="mt-2 max-h-72 overflow-auto rounded-md border border-border bg-inset p-3 font-mono text-[11px] leading-5 text-fg">
                {JSON.stringify(occurrence.recordedValue, null, 2)}
              </pre>
            )}
            <dl className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-[10px] text-muted-foreground">
              <div>
                <dt className="inline uppercase tracking-wider">Envelope </dt>
                <dd className="inline font-mono text-fg">
                  {inputBoundary
                    ? "input"
                    : messageBoundary
                      ? "messages"
                    : String(descriptor.envelopeKind ?? "unknown")}
                </dd>
              </div>
              <div>
                <dt className="inline uppercase tracking-wider">JSON type </dt>
                <dd className="inline font-mono text-fg">
                  {String(descriptor.jsonKind ?? "unknown")}
                </dd>
              </div>
              <div>
                <dt className="inline uppercase tracking-wider">Sequence </dt>
                <dd className="inline font-mono text-fg">
                  {occurrence.sequenceIndex}
                </dd>
              </div>
            </dl>
            <Button
              className="mt-3"
              disabled={busy}
              onClick={() =>
                void decide("recorded")
              }
            >
              Continue unchanged
            </Button>
          </div>

          <div className="min-w-0">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Badge tone="edited">Edited</Badge>
                <span className="text-[11px] text-muted-foreground">
                  {inputBoundary
                    ? "Preserve parameter keys and recorded JSON types"
                    : messageBoundary
                      ? "Roles are locked; preserve every field and nested JSON type"
                      : modelOutputBoundary
                        ? "Preserve every response field and nested JSON type"
                        : "Preserve the recorded envelope and JSON type"}
                </span>
              </div>
              <Braces size={14} className="text-muted-foreground" aria-hidden />
            </div>
            <p className="mt-2 text-[11px] text-muted-foreground">
              Starts with the recorded value. Change the experimental value
              here before continuing the run.
            </p>
            {messageBoundary && recordedMessages ? (
              <>
                <ol className="mt-2 space-y-2" aria-label="Edited messages">
                  {recordedMessages.map((message, index) => (
                    <li
                      key={`${message.role}-${index}`}
                      className="rounded-md border border-border bg-control p-3"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <label
                          className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground"
                          htmlFor={`breakpoint-message-${occurrence.id}-${index}`}
                        >
                          Message {index + 1} fields
                        </label>
                        <Badge tone="recorded">{message.role} · locked</Badge>
                      </div>
                      <div className="mt-2">
                        <StructuredJsonEditor
                          value={
                            editedMessageValues[index] ?? message.fields
                          }
                          label={`${message.role} message fields`}
                          onChange={(nextValue) => {
                            const nextValues = [...editedMessageValues];
                            nextValues[index] = nextValue;
                            setEditedMessageValues(nextValues);
                            const nextRaw = [...editedMessageFields];
                            nextRaw[index] = JSON.stringify(
                              nextValue,
                              null,
                              2,
                            );
                            setEditedMessageFields(nextRaw);
                          }}
                        />
                      </div>
                      <details className="mt-2 rounded-md border border-border bg-bg/50">
                        <summary className="cursor-pointer px-3 py-2 text-[10px] font-medium text-muted-foreground">
                          Advanced · raw message JSON
                        </summary>
                        <div className="border-t border-border p-2">
                          <textarea
                            id={`breakpoint-message-${occurrence.id}-${index}`}
                            ref={(element) => {
                              messageEditorRefs.current[index] = element;
                            }}
                            rows={6}
                            value={editedMessageFields[index] ?? ""}
                            onChange={(event) => {
                              const raw = event.currentTarget.value;
                              const next = [...editedMessageFields];
                              next[index] = raw;
                              setEditedMessageFields(next);
                              try {
                                const parsed = JSON.parse(raw);
                                if (
                                  typeof parsed === "object" &&
                                  parsed !== null &&
                                  !Array.isArray(parsed) &&
                                  !("role" in parsed)
                                ) {
                                  const nextValues = [
                                    ...editedMessageValues,
                                  ];
                                  nextValues[index] = parsed;
                                  setEditedMessageValues(nextValues);
                                }
                              } catch {
                                // Keep the raw draft so validation can explain it.
                              }
                            }}
                            className={editorClass}
                            aria-label={`Advanced raw JSON for message ${index + 1}, role ${message.role} locked`}
                            spellCheck={false}
                          />
                        </div>
                      </details>
                    </li>
                  ))}
                </ol>
                <details className="mt-2 rounded-md border border-border bg-control">
                  <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-fg">
                    Advanced model request fields
                  </summary>
                  <div className="border-t border-border p-3">
                    <p className="mb-2 text-[11px] text-muted-foreground">
                      Edit model, temperature, tool choice, or other captured
                      request fields. Message roles remain locked above.
                    </p>
                    <textarea
                      ref={editorRef}
                      rows={8}
                      value={editedJson}
                      onChange={(event) =>
                        setEditedJson(event.currentTarget.value)
                      }
                      className={editorClass}
                      aria-label="Advanced model request JSON"
                      spellCheck={false}
                    />
                  </div>
                </details>
              </>
            ) : (
              <>
                <div className="mt-2 rounded-md border border-border bg-control p-3">
                  <StructuredJsonEditor
                    value={editedValue}
                    label={
                      inputBoundary
                        ? "Operation input"
                        : modelOutputBoundary
                          ? "Model output"
                          : "Operation result"
                    }
                    onChange={(nextValue) => {
                      setEditedValue(nextValue);
                      setEditedJson(JSON.stringify(nextValue, null, 2));
                    }}
                  />
                </div>
                <details className="mt-2 rounded-md border border-border bg-control">
                  <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-fg">
                    Advanced · raw boundary JSON
                  </summary>
                  <div className="border-t border-border p-3">
                    <p className="mb-2 text-[11px] text-muted-foreground">
                      Keys and recorded JSON types are validated before the
                      decision is committed.
                    </p>
                    <textarea
                      ref={editorRef}
                      rows={11}
                      value={editedJson}
                      onChange={(event) => {
                        const raw = event.currentTarget.value;
                        setEditedJson(raw);
                        try {
                          setEditedValue(JSON.parse(raw));
                        } catch {
                          // Preserve an incomplete raw draft until submission.
                        }
                      }}
                      className={editorClass}
                      aria-label={
                        inputBoundary
                          ? "Advanced edited breakpoint input JSON"
                          : modelOutputBoundary
                            ? "Advanced edited complete model output JSON"
                            : "Advanced edited breakpoint result JSON"
                      }
                      aria-invalid={Boolean(
                        occurrence.validationErrors.length,
                      )}
                      aria-describedby={
                        occurrence.validationErrors.length
                          ? "breakpoint-validation-errors"
                          : undefined
                      }
                      spellCheck={false}
                    />
                  </div>
                </details>
              </>
            )}
            {occurrence.validationErrors.length ? (
              <ul
                id="breakpoint-validation-errors"
                className="mt-2 space-y-1 text-[11px] text-danger-fg"
                role="alert"
              >
                {occurrence.validationErrors.map((message) => (
                  <li key={message}>{message}</li>
                ))}
              </ul>
            ) : null}
            <Button
              className="mt-3"
              disabled={busy}
              onClick={continueEdited}
            >
              Apply edit and continue
            </Button>
          </div>
        </div>
      ) : null}

      <p className="sr-only" aria-live="assertive">
        {statusLabel(attempt.status)}
      </p>
    </section>
  );
}
