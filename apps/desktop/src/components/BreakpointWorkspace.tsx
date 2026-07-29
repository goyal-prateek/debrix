import { invoke } from "@tauri-apps/api/core";
import {
  Braces,
  Check,
  Circle,
  CirclePause,
  LoaderCircle,
  Play,
  Square,
} from "lucide-react";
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
  type ExecutionTimelineStep,
} from "../lib/branchBoundaryUi";
import type {
  BranchAttemptStatus,
  BranchBoundaryKind,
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
  timelineSteps?: ExecutionTimelineStep[];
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

export function editedBoundaryChanged(
  editedValue: unknown,
  baselineValue: unknown,
): boolean {
  return !sameJson(editedValue, baselineValue);
}

export function shouldResetBreakpointEditor(
  initializedOccurrenceId: string | null | undefined,
  nextOccurrenceId: string | null,
): boolean {
  return initializedOccurrenceId !== nextOccurrenceId;
}

export function breakpointEditableValue(
  boundaryKind: BranchBoundaryKind | undefined,
  boundaryValue: unknown,
): unknown {
  if (
    (boundaryKind === "result" || boundaryKind === "error") &&
    typeof boundaryValue === "object" &&
    boundaryValue !== null &&
    "value" in boundaryValue
  ) {
    return boundaryValue.value;
  }
  if (
    boundaryKind === "model_output" &&
    typeof boundaryValue === "object" &&
    boundaryValue !== null &&
    "value" in boundaryValue &&
    typeof boundaryValue.value === "object" &&
    boundaryValue.value !== null &&
    "content" in boundaryValue.value
  ) {
    return boundaryValue.value.content;
  }
  return boundaryValue;
}

export function replaceBreakpointEditableValue(
  boundaryKind: BranchBoundaryKind | undefined,
  boundaryValue: unknown,
  nextEditableValue: unknown,
): unknown {
  if (
    (boundaryKind === "result" || boundaryKind === "error") &&
    typeof boundaryValue === "object" &&
    boundaryValue !== null &&
    "value" in boundaryValue
  ) {
    return { ...boundaryValue, value: nextEditableValue };
  }
  if (
    boundaryKind === "model_output" &&
    typeof boundaryValue === "object" &&
    boundaryValue !== null &&
    "value" in boundaryValue &&
    typeof boundaryValue.value === "object" &&
    boundaryValue.value !== null &&
    "content" in boundaryValue.value
  ) {
    return {
      ...boundaryValue,
      value: { ...boundaryValue.value, content: nextEditableValue },
    };
  }
  return nextEditableValue;
}

function breakpointEditorLabel(
  boundaryKind: BranchBoundaryKind | undefined,
): string {
  return {
    input: "Tool input",
    result: "Tool output",
    error: "Tool error",
    messages: "Model messages",
    model_output: "LLM response",
  }[boundaryKind ?? "input"];
}

function breakpointEditorHelp(
  boundaryKind: BranchBoundaryKind | undefined,
): string {
  return {
    input: "Edit the arguments the tool will receive.",
    result: "Edit the value the tool will return.",
    error: "Edit the error the tool will return.",
    messages:
      "Edit the system, user, assistant, or tool message content sent to the model.",
    model_output: "Edit the response returned by the model.",
  }[boundaryKind ?? "input"];
}

export function BreakpointWorkspace({
  view,
  branchOverride,
  experimentSessionId,
  timelineSteps,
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
  const messageBoundary = rule?.boundaryKind === "messages";
  const modelOutputBoundary = rule?.boundaryKind === "model_output";
  const hasPriorEdit = view.afterDivergence;
  const boundaryValue = hasPriorEdit
    ? occurrence?.currentValue
    : occurrence?.recordedValue;
  const [editedJson, setEditedJson] = useState(() =>
    occurrence ? JSON.stringify(boundaryValue, null, 2) : "",
  );
  const [editedValue, setEditedValue] = useState<unknown>(
    () => boundaryValue ?? null,
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const editedValueRef = useRef<unknown>(boundaryValue ?? null);
  const initializedOccurrenceIdRef = useRef<string | null | undefined>(
    occurrence?.id,
  );

  useEffect(() => {
    const nextOccurrenceId = occurrence?.id ?? null;
    if (
      !shouldResetBreakpointEditor(
        initializedOccurrenceIdRef.current,
        nextOccurrenceId,
      )
    ) {
      return;
    }
    initializedOccurrenceIdRef.current = nextOccurrenceId;
    setEditedJson(
      occurrence ? JSON.stringify(boundaryValue, null, 2) : "",
    );
    setEditedValue(boundaryValue ?? null);
    editedValueRef.current = boundaryValue ?? null;
    setError(null);
  }, [boundaryValue, occurrence?.id]);

  useEffect(() => {
    if (!occurrence?.validationErrors.length) return;
    editorRef.current?.focus();
  }, [occurrence?.validationErrors]);

  const updateEditedValue = (nextValue: unknown) => {
    editedValueRef.current = nextValue;
    setEditedValue(nextValue);
    setEditedJson(JSON.stringify(nextValue, null, 2));
  };

  const updateMessageContent = (index: number, nextContent: unknown) => {
    if (
      typeof editedValue !== "object" ||
      editedValue === null ||
      !("messages" in editedValue) ||
      !Array.isArray(editedValue.messages)
    ) {
      return;
    }
    const currentMessage = editedValue.messages[index];
    if (
      typeof currentMessage !== "object" ||
      currentMessage === null ||
      Array.isArray(currentMessage)
    ) {
      return;
    }
    const nextMessages = [...editedValue.messages];
    nextMessages[index] = { ...currentMessage, content: nextContent };
    updateEditedValue({ ...editedValue, messages: nextMessages });
  };

  const decide = useCallback(
    async (
      resolution: "recorded" | "live" | "edited" | "cancel",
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

  const continueEdited = async () => {
    try {
      // The structured editor is the default editing surface. Read its value
      // from a ref updated in the same input event so a fast click cannot race
      // React's state render and submit the previous mirrored JSON string.
      JSON.parse(editedJson);
      const nextEditedValue = editedValueRef.current;
      if (!editedBoundaryChanged(nextEditedValue, boundaryValue)) {
        setError({
          title: "Edited input is unchanged",
          message:
            "Change at least one value, or invoke the recorded input instead.",
          retryable: true,
        });
        editorRef.current?.focus();
        return;
      }
      await decide("edited", nextEditedValue);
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
  const awaitingOccurrence =
    attempt.status === "waiting" && occurrence === null;
  const occurrenceControlFailed = occurrence?.state === "control_failed";
  const occurrenceCancelled = occurrence?.state === "cancelled";
  const waiting =
    awaitingDecision ||
    awaitingDelivery ||
    awaitingOccurrence ||
    occurrenceControlFailed ||
    occurrenceCancelled;
  const editedMessages = editableMessages(editedValue);
  const promptMessages =
    editedMessages?.flatMap((message, index) =>
      "content" in message.fields && message.fields.content !== null
        ? [{ ...message, index, content: message.fields.content }]
        : [],
    ) ?? [];
  const serializedBoundaryValue = occurrence
    ? JSON.stringify(boundaryValue, null, 2)
    : "";
  const hasUnsavedEdit =
    occurrence !== null &&
    (editedBoundaryChanged(editedValue, boundaryValue) ||
      editedJson !== serializedBoundaryValue);
  const controlledRules =
    branch?.boundaryRules
      .slice()
      .sort((left, right) => left.ordinal - right.ordinal) ?? [];
  const timeline =
    timelineSteps && timelineSteps.length > 0
      ? timelineSteps
      : controlledRules.map((value) => ({
          spanId: value.baselineSpanId,
          sequenceIndex: value.sequenceIndex,
          operationName: value.operationName,
          operationKind: value.operationKind,
          agentScope: value.agentScope,
          isBreakpoint: value.role === "selected",
          boundaryKind:
            value.role === "selected" ? value.boundaryKind : null,
        }));
  const completedControlledRule =
    attempt.prefixCursor > 0
      ? controlledRules[attempt.prefixCursor - 1] ?? null
      : null;
  const completedThroughSequence = occurrence
    ? occurrence.state === "delivered"
      ? occurrence.sequenceIndex
      : occurrence.sequenceIndex - 1
    : (completedControlledRule?.sequenceIndex ?? -1);
  const activeSequence =
    attempt.status === "waiting" && occurrence
      ? occurrence.sequenceIndex
      : (timeline.find(
          (value) => value.sequenceIndex > completedThroughSequence,
        )?.sequenceIndex ?? null);
  const currentStepIndex =
    activeSequence === null
      ? -1
      : timeline.findIndex(
          (value) => value.sequenceIndex === activeSequence,
        );
  const heading = occurrenceControlFailed
    ? "Breakpoint control failed"
    : occurrenceCancelled
      ? "Breakpoint cancelled"
      : awaitingOccurrence
        ? "Waiting for breakpoint data"
        : awaitingDelivery
          ? "Decision committed"
          : statusLabel(attempt.status);
  let statusDescription =
    "The selected decision was delivered; downstream operations are Live.";
  if (attempt.status === "armed") {
    statusDescription = "Run the connected Python agent normally.";
  } else if (attempt.status === "replaying") {
    statusDescription = "Debrix is returning the exact frozen prefix.";
  } else if (occurrenceControlFailed) {
    statusDescription =
      "This run can no longer receive a decision. Cancel it and start a new attempt.";
  } else if (occurrenceCancelled) {
    statusDescription =
      "This breakpoint was cancelled. Start a new attempt to continue experimenting.";
  } else if (awaitingOccurrence) {
    statusDescription =
      "The agent is connected. The editor will appear here as soon as the SDK registers the selected boundary.";
  } else if (awaitingDecision) {
    statusDescription =
      "The SDK operation is blocked until one valid terminal decision is committed.";
  } else if (awaitingDelivery) {
    statusDescription =
      "The decision is saved. Debrix is waiting for the SDK process to collect it.";
  }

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
              {heading}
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
            {statusDescription}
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

      {timeline.length ? (
        <div className="border-t border-border/70 px-4 py-4">
          <div className="mb-3 flex flex-wrap items-end justify-between gap-2">
            <div>
              <h3 className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                Execution timeline
              </h3>
              <p className="mt-1 text-[11px] text-muted-foreground">
                All captured model and tool operations are shown. Selected
                breakpoints are highlighted.
              </p>
            </div>
            <span className="font-mono text-[10px] text-muted-foreground">
              {timeline.filter(
                (value) => value.sequenceIndex <= completedThroughSequence,
              ).length}
              /{timeline.length} completed
            </span>
          </div>
          <ol
            className="relative ml-2 border-l border-border"
            aria-label="Experiment execution timeline"
          >
            {timeline.map((timelineStep, index) => {
              const isCurrent = index === currentStepIndex;
              const isComplete =
                timelineStep.sequenceIndex <= completedThroughSequence;
              let state = "Upcoming";
              if (isComplete) state = "Completed";
              else if (isCurrent && occurrenceControlFailed) {
                state = "Control failed";
              } else if (isCurrent && occurrenceCancelled) {
                state = "Cancelled";
              } else if (isCurrent && attempt.status === "armed") {
                state = "Waiting to start";
              } else if (isCurrent && awaitingOccurrence) {
                state = "Connecting";
              } else if (isCurrent && awaitingDelivery) {
                state = "Applying decision";
              } else if (
                isCurrent &&
                (attempt.status === "replaying" ||
                  attempt.status === "running_live")
              ) {
                state = "Running live";
              } else if (isCurrent) {
                state = "Paused here";
              }
              const currentIsRunning =
                isCurrent &&
                (attempt.status === "replaying" ||
                  attempt.status === "running_live" ||
                  awaitingOccurrence);
              return (
                <li
                  key={timelineStep.spanId}
                  className={`relative ml-5 pb-4 last:pb-0 ${
                    isCurrent ? "text-fg" : "text-muted-foreground"
                  }`}
                  aria-current={isCurrent ? "step" : undefined}
                >
                  <span
                    className={`absolute -left-[1.82rem] top-0.5 flex h-4 w-4 items-center justify-center rounded-full border ${
                      isComplete
                        ? "border-verify bg-verify text-bg"
                        : isCurrent
                          ? "border-warning-border bg-warning-bg text-warning-fg"
                          : timelineStep.isBreakpoint
                            ? "border-primary bg-primary/10 text-primary"
                          : "border-border bg-panel"
                    }`}
                    aria-hidden
                  >
                    {isComplete ? (
                      <Check size={10} />
                    ) : currentIsRunning ? (
                      <LoaderCircle
                        size={10}
                        className="animate-spin motion-reduce:animate-none"
                      />
                    ) : isCurrent ? (
                      <CirclePause size={10} />
                    ) : (
                      <Circle size={7} />
                    )}
                  </span>
                  <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <p className="text-xs font-medium">
                        {timelineStep.operationName}
                      </p>
                      {timelineStep.isBreakpoint ? (
                        <Badge tone="edited">Breakpoint</Badge>
                      ) : null}
                    </div>
                    <span className="text-[10px] font-medium uppercase tracking-wider">
                      {state}
                    </span>
                  </div>
                  <p className="mt-0.5 font-mono text-[10px]">
                    #{timelineStep.sequenceIndex} ·{" "}
                    {timelineStep.agentScope ?? "unscoped"} ·{" "}
                    {timelineStep.operationKind}
                    {timelineStep.boundaryKind
                      ? ` · ${boundaryMoment(timelineStep.boundaryKind)}`
                      : ""}
                  </p>
                </li>
              );
            })}
          </ol>
        </div>
      ) : null}

      {error && !awaitingDecision ? (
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
        <div className="border-t border-warning-border/60 p-4">
          <div className="mx-auto max-w-4xl">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <Badge
                    tone={
                      hasUnsavedEdit
                        ? "edited"
                        : hasPriorEdit
                          ? "live"
                          : "recorded"
                    }
                  >
                    {hasUnsavedEdit
                      ? "Edited"
                      : hasPriorEdit
                        ? "Live"
                        : "Recorded"}
                  </Badge>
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
                <h3 className="mt-3 text-sm font-semibold text-fg">
                  {breakpointEditorLabel(rule?.boundaryKind)}
                </h3>
                <p className="mt-1 text-xs text-muted-foreground">
                  {breakpointEditorHelp(rule?.boundaryKind)}
                </p>
              </div>
              <span className="font-mono text-[10px] text-muted-foreground">
                sequence {occurrence.sequenceIndex}
              </span>
            </div>

            {messageBoundary ? (
              promptMessages.length ? (
                <ol
                  className="mt-4 space-y-3"
                  aria-label="Editable model messages"
                >
                  {promptMessages.map((message) => (
                    <li
                      key={`${message.role}-${message.index}`}
                      className="rounded-md border border-border bg-control p-3"
                    >
                      <div className="mb-2 flex items-center justify-between gap-2">
                        <span className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                          Message {message.index + 1}
                        </span>
                        <Badge tone="recorded">
                          {message.role} · role locked
                        </Badge>
                      </div>
                      <StructuredJsonEditor
                        value={message.content}
                        label={`${message.role} content`}
                        onChange={(nextContent) =>
                          updateMessageContent(message.index, nextContent)
                        }
                      />
                    </li>
                  ))}
                </ol>
              ) : (
                <StatusBanner tone="warning" className="mt-4">
                  No editable message content was captured. Use the advanced
                  request JSON if you need to inspect the complete request.
                </StatusBanner>
              )
            ) : (
              <div className="mt-4 rounded-md border border-border bg-control p-3">
                <StructuredJsonEditor
                  value={breakpointEditableValue(
                    rule?.boundaryKind,
                    editedValue,
                  )}
                  label={breakpointEditorLabel(rule?.boundaryKind)}
                  onChange={(nextEditableValue) =>
                    updateEditedValue(
                      replaceBreakpointEditableValue(
                        rule?.boundaryKind,
                        editedValue,
                        nextEditableValue,
                      ),
                    )
                  }
                />
              </div>
            )}

            <details className="mt-3 rounded-md border border-border bg-control">
              <summary className="flex cursor-pointer items-center gap-2 px-3 py-2 text-xs font-medium text-muted-foreground">
                <Braces size={13} aria-hidden />
                Advanced · complete boundary JSON
              </summary>
              <div className="border-t border-border p-3">
                <p className="mb-2 text-[11px] text-muted-foreground">
                  Debrix preserves this complete envelope for validation. Most
                  investigations only need the focused editor above.
                </p>
                <textarea
                  ref={editorRef}
                  rows={11}
                  value={editedJson}
                  onChange={(event) => {
                    const raw = event.currentTarget.value;
                    setEditedJson(raw);
                    try {
                      const parsed = JSON.parse(raw);
                      editedValueRef.current = parsed;
                      setEditedValue(parsed);
                    } catch {
                      // Preserve an incomplete raw draft until submission.
                    }
                  }}
                  className={editorClass}
                  aria-label="Advanced complete breakpoint boundary JSON"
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

            {occurrence.validationErrors.length ? (
              <ul
                id="breakpoint-validation-errors"
                className="mt-3 space-y-1 text-[11px] text-danger-fg"
                role="alert"
              >
                {occurrence.validationErrors.map((message) => (
                  <li key={message}>{message}</li>
                ))}
              </ul>
            ) : null}

            <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-border/70 pt-4">
              <p className="text-xs text-muted-foreground">
                {hasUnsavedEdit
                  ? "Your edit will be applied at this breakpoint; downstream execution stays live."
                  : `No changes detected. The ${hasPriorEdit ? "live" : "recorded"} value will be used.`}
              </p>
              <Button
                variant="primary"
                disabled={busy}
                onClick={() =>
                  void (hasUnsavedEdit
                    ? continueEdited()
                    : decide(hasPriorEdit ? "live" : "recorded"))
                }
              >
                {busy
                  ? "Continuing…"
                  : hasUnsavedEdit
                    ? "Apply edit and continue"
                    : hasPriorEdit
                      ? "Continue with live value"
                      : "Continue unchanged"}
              </Button>
            </div>

            {error ? (
              <div className="mt-3">
                <StatusBanner tone={error.retryable ? "warning" : "failure"}>
                  <p className="font-medium">{error.title}</p>
                  <p className="mt-1 text-xs">{error.message}</p>
                </StatusBanner>
              </div>
            ) : null}
          </div>
        </div>
      ) : null}

      <p className="sr-only" aria-live="assertive">
        {statusLabel(attempt.status)}
      </p>
    </section>
  );
}
