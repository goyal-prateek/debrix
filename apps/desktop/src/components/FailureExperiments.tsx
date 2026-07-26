import { invoke } from "@tauri-apps/api/core";
import {
  CheckCircle2,
  ChevronDown,
  ExternalLink,
  FlaskConical,
  GitBranch,
  Play,
  RefreshCw,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FailureExperimentSection } from "../app/router";
import { executionTimeline } from "../lib/branchBoundaryUi";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import type {
  BranchBoundaryCandidate,
  BranchBoundaryPreview,
  BranchControlView,
  BranchGraph,
  BranchId,
  BranchWorkspaceNode,
  ExperimentControlView,
  ExperimentSession,
  ExperimentSessionList,
  FailureDetail,
  FailureId,
  PromoteExperimentSessionResult,
  ReplaySession,
} from "../lib/types";
import { BreakpointWorkspace } from "./BreakpointWorkspace";
import { FailureBranches } from "./FailureBranches";
import { FailureReproductions } from "./FailureReproductions";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { cn } from "./ui/cn";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  detail: FailureDetail;
  initialSection?: FailureExperimentSection | "setup";
  targetBranchId?: string;
  targetOccurrenceId?: string;
  activeReplay: ReplaySession | null;
  onReplayStateChanged: () => Promise<void>;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onOpenFailure: (failureId: FailureId) => void;
  onOpenVerification: () => void;
  onReload: () => Promise<FailureDetail>;
};

type Panel = "setup" | "baseline" | "branches" | null;

const controlClass =
  "w-full rounded-md border border-input bg-control px-3 py-2 text-sm text-fg outline-none transition-colors focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

function modeCardClass(active: boolean): string {
  return cn(
    "group min-h-28 cursor-pointer rounded-lg border p-4 text-left transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none disabled:cursor-not-allowed disabled:opacity-50",
    active
      ? "border-border-strong bg-surface-active"
      : "border-border bg-bg hover:border-border-strong hover:bg-surface-hover",
  );
}

function safeError(value: unknown): FailureErrorPresentation {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
}

function candidateKey(candidate: BranchBoundaryCandidate): string {
  return `${candidate.spanId}:${candidate.boundaryKind}`;
}

function formatTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.valueOf()) ? value : date.toLocaleString();
}

function statusTone(
  status: ExperimentSession["status"],
): "neutral" | "live" | "warning" | "verified" | "failed" {
  if (status === "paused") return "warning";
  if (
    status === "armed" ||
    status === "replaying" ||
    status === "running_live"
  ) {
    return "live";
  }
  if (status === "completed" || status === "promoted") return "verified";
  if (status === "failed") return "failed";
  return "neutral";
}

function statusLabel(status: ExperimentSession["status"]): string {
  return {
    draft: "Draft",
    armed: "Armed",
    replaying: "Running",
    paused: "Paused",
    running_live: "Running",
    completed: "Completed",
    cancelled: "Cancelled",
    failed: "Failed",
    promoted: "Branch created",
    discarded: "Discarded",
  }[status];
}

function isRunning(session: ExperimentSession): boolean {
  return ["armed", "replaying", "paused", "running_live"].includes(
    session.status,
  );
}

function breakpointLabel(candidate: BranchBoundaryCandidate): string {
  const kind = {
    input: "Input",
    result: "Output",
    error: "Error",
    messages: "Messages and model request",
    model_output: "Model output",
  }[candidate.boundaryKind];
  const server = candidate.operationServer
    ? `${candidate.operationServer} / `
    : "";
  return `${server}${candidate.operationName} · ${kind}`;
}

export function FailureExperiments({
  detail,
  initialSection,
  targetBranchId,
  targetOccurrenceId,
  activeReplay,
  onReplayStateChanged,
  onOpenTrace,
  onOpenFailure,
  onOpenVerification,
  onReload,
}: Props) {
  const failureId = detail.failure.id;
  const [panel, setPanel] = useState<Panel>(
    initialSection === "setup"
      ? "setup"
      : initialSection === "baseline"
      ? "baseline"
      : initialSection === "branches" || targetBranchId
        ? "branches"
        : null,
  );
  const [sessions, setSessions] = useState<ExperimentSession[]>([]);
  const [graph, setGraph] = useState<BranchGraph | null>(null);
  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(
    null,
  );
  const [control, setControl] = useState<ExperimentControlView | null>(null);
  const [preview, setPreview] = useState<BranchBoundaryPreview | null>(null);
  const [parentBranchId, setParentBranchId] = useState<BranchId | null>(
    targetBranchId ? (targetBranchId as BranchId) : null,
  );
  const [expectedEffect, setExpectedEffect] = useState("");
  const [selectedBreakpoints, setSelectedBreakpoints] = useState<Set<string>>(
    new Set(),
  );
  const [customTitle, setCustomTitle] = useState("");
  const [constantsJson, setConstantsJson] = useState("{}");
  const [busy, setBusy] = useState(false);
  const [armingSessionId, setArmingSessionId] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);
  const [sessionActionError, setSessionActionError] = useState<{
    sessionId: string;
    error: FailureErrorPresentation;
    verificationActive: boolean;
  } | null>(null);
  const setupHeadingRef = useRef<HTMLHeadingElement>(null);
  const baselineActive = panel === "baseline";
  const setupActive = panel === "setup";

  const selectedSession =
    sessions.find((session) => session.id === selectedSessionId) ??
    sessions.find((session) => !["promoted", "discarded"].includes(session.status)) ??
    sessions[0] ??
    null;
  const activeSession = sessions.find(isRunning) ?? null;
  const activeTimeline = useMemo(
    () =>
      activeSession
        ? executionTimeline(
            detail.snapshot.spans,
            activeSession.branch.boundaryRules,
          )
        : [],
    [activeSession, detail.snapshot.spans],
  );

  const refreshControl = useCallback(
    async (session: ExperimentSession | null) => {
      if (!session || !isRunning(session)) {
        setControl(null);
        return;
      }
      const next = await invoke<ExperimentControlView>(
        "get_experiment_control",
        { input: { sessionId: session.id } },
      );
      setControl(next);
      setSessions((current) =>
        current.map((value) => (value.id === next.session.id ? next.session : value)),
      );
    },
    [],
  );

  const refresh = useCallback(
    async (announce = false) => {
      if (announce) setRefreshing(true);
      try {
        const [sessionList, branchView] = await Promise.all([
          invoke<ExperimentSessionList>("list_experiment_sessions", {
            failureId,
          }),
          invoke<BranchControlView>("get_branch_control_view", { failureId }),
        ]);
        setSessions(sessionList.sessions);
        setGraph(branchView.graph);
        setSelectedSessionId((current) =>
          current &&
          sessionList.sessions.some((session) => session.id === current)
            ? current
            : (sessionList.sessions.find(
                (session) => !["promoted", "discarded"].includes(session.status),
              )?.id ?? sessionList.sessions[0]?.id ?? null),
        );
        const active = sessionList.sessions.find(isRunning) ?? null;
        await refreshControl(active);
        setError(null);
      } catch (value) {
        setError(safeError(value));
      } finally {
        if (announce) setRefreshing(false);
      }
    },
    [failureId, refreshControl],
  );

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    const active = sessions.find(isRunning);
    if (!active) return;
    const timer = window.setInterval(() => void refresh(), 750);
    return () => window.clearInterval(timer);
  }, [refresh, sessions]);

  useEffect(() => {
    if (panel !== "setup") return;
    let current = true;
    setPreview(null);
    setSelectedBreakpoints(new Set());
    const previewRequest = invoke<BranchBoundaryPreview>(
      "preview_branch_boundaries",
      {
        input: {
          failureId,
          ...(parentBranchId ? { parentBranchId } : {}),
        },
      },
    );
    const parentWorkspaceRequest = parentBranchId
      ? invoke<BranchWorkspaceNode>("get_branch_workspace_node", {
          input: { failureId, branchId: parentBranchId },
        })
      : Promise.resolve(null);
    void Promise.all([previewRequest, parentWorkspaceRequest])
      .then(([value, parentWorkspace]) => {
        if (!current) return;
        setPreview(value);
        if (!parentWorkspace) return;
        const editedRuleIds = new Set(
          parentWorkspace.attempts[0]?.occurrences
            .filter((record) => record.decision?.provenance === "edited")
            .map((record) => record.occurrence.boundaryRuleId) ?? [],
        );
        const editedRules = parentWorkspace.branch.boundaryRules.filter(
          (rule) => editedRuleIds.has(rule.id),
        );
        setSelectedBreakpoints(
          new Set(
            value.candidates
              .filter((candidate) =>
                editedRules.some(
                  (rule) =>
                    rule.boundaryKind === candidate.boundaryKind &&
                    rule.operationKind === candidate.operationKind &&
                    rule.operationName === candidate.operationName &&
                    rule.operationServer === candidate.operationServer &&
                    rule.agentScope === candidate.agentScope,
                ),
              )
              .map(candidateKey),
          ),
        );
      })
      .catch((value) => {
        if (current) setError(safeError(value));
      });
    return () => {
      current = false;
    };
  }, [failureId, panel, parentBranchId]);

  const selectedCandidates = useMemo(
    () =>
      preview?.candidates.filter((candidate) =>
        selectedBreakpoints.has(candidateKey(candidate)),
      ) ?? [],
    [preview, selectedBreakpoints],
  );

  const openSetup = (
    parent: BranchId | null = null,
    focusHeading = true,
  ) => {
    setParentBranchId(parent);
    const parentBranch = graph?.nodes.find(
      (node) => node.branch.id === parent,
    )?.branch;
    setExpectedEffect(
      parentBranch ? `Continue testing: ${parentBranch.hypothesis}` : "",
    );
    setPanel("setup");
    setError(null);
    if (focusHeading) {
      window.setTimeout(() => setupHeadingRef.current?.focus(), 0);
    }
  };

  const toggleSetup = () => {
    if (setupActive) {
      setPanel(null);
      setError(null);
      return;
    }
    openSetup(parentBranchId, false);
  };

  const toggleBaseline = () => {
    setPanel(baselineActive ? null : "baseline");
    setError(null);
  };

  const createSession = async () => {
    if (!expectedEffect.trim() || selectedCandidates.length === 0) return;
    let constants: unknown;
    try {
      constants = JSON.parse(constantsJson);
    } catch {
      setError({
        title: "Experiment constants are not valid JSON",
        message: "Fix the Advanced JSON object. Constants are metadata only.",
        retryable: true,
      });
      return;
    }
    if (
      typeof constants !== "object" ||
      constants === null ||
      Array.isArray(constants)
    ) {
      setError({
        title: "Experiment constants must be a JSON object",
        message: "Use an object such as {}. Constants are never agent inputs.",
        retryable: true,
      });
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const session = await invoke<ExperimentSession>(
        "create_experiment_session",
        {
          input: {
            failureId,
            ...(parentBranchId ? { parentBranchId } : {}),
            expectedEffect: expectedEffect.trim(),
            breakpoints: selectedCandidates.map((candidate) => ({
              spanId: candidate.spanId,
              boundaryKind: candidate.boundaryKind,
            })),
            ...(customTitle.trim() ? { title: customTitle.trim() } : {}),
            constants,
          },
        },
      );
      setSessions((current) => [session, ...current]);
      setSelectedSessionId(session.id);
      setPanel(null);
      setExpectedEffect("");
      setCustomTitle("");
      setConstantsJson("{}");
    } catch (value) {
      setError(safeError(value));
    } finally {
      setBusy(false);
    }
  };

  const arm = async (session: ExperimentSession) => {
    if (armingSessionId) return;
    setArmingSessionId(session.id);
    setError(null);
    setSessionActionError(null);
    try {
      const next = await invoke<ExperimentSession>("arm_experiment_session", {
        input: { sessionId: session.id },
      });
      setSessions((current) =>
        current.map((value) => (value.id === next.id ? next : value)),
      );
      setSelectedSessionId(next.id);
      await refreshControl(next);
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      setSessionActionError({
        sessionId: session.id,
        error: safeError(value),
        verificationActive:
          structured?.code === "VERIFICATION_CONFLICT" &&
          structured.details?.reason === "verification_active",
      });
      await refresh();
    } finally {
      setArmingSessionId(null);
    }
  };

  const promote = async (session: ExperimentSession) => {
    setBusy(true);
    setError(null);
    try {
      const result = await invoke<PromoteExperimentSessionResult>(
        "promote_experiment_session",
        {
          input: {
            sessionId: session.id,
            expectedVersion: session.version,
          },
        },
      );
      setSessions((current) =>
        current.map((value) =>
          value.id === result.session.id ? result.session : value,
        ),
      );
      await refresh();
    } catch (value) {
      setError(safeError(value));
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  const discard = async (session: ExperimentSession) => {
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<ExperimentSession>(
        "discard_experiment_session",
        {
          input: {
            sessionId: session.id,
            expectedVersion: session.version,
          },
        },
      );
      setSessions((current) =>
        current.map((value) => (value.id === next.id ? next : value)),
      );
    } catch (value) {
      setError(safeError(value));
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  const openSessionResult = (session: ExperimentSession) => {
    const traceId = session.latestAttempt?.resultTraceId;
    if (traceId) onOpenTrace(traceId, null);
  };

  const breakpointView: BranchControlView | null =
    activeSession && control?.session.id === activeSession.id
      ? {
          graph: {
            failureId,
            originalSnapshotId: "",
            originalSnapshotDigest: "",
            nodes: [],
          },
          activeAttempt: control.session.latestAttempt,
          occurrence: control.occurrence,
          decision: control.decision,
          afterDivergence: control.session.interventions.some(
            (intervention) => intervention.provenance === "edited",
          ),
        }
      : null;

  if (activeSession) {
    return (
      <div className="mx-auto w-full min-w-0 max-w-[96rem] space-y-3 p-4 sm:p-5">
        <header className="flex flex-wrap items-start justify-between gap-3 border-b border-border pb-3">
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={statusTone(activeSession.status)}>
                {statusLabel(activeSession.status)}
              </Badge>
              <span className="text-xs text-muted-foreground">
                Attempt {activeSession.latestAttempt?.attemptNumber ?? 1}
              </span>
            </div>
            <h2 className="mt-2 text-base font-semibold text-fg">
              Live experiment
            </h2>
            <p className="mt-1 text-xs text-muted-foreground">
              {activeSession.expectedEffect}
            </p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            disabled={refreshing}
            onClick={() => void refresh(true)}
          >
            <RefreshCw
              size={14}
              className={refreshing ? "animate-spin" : ""}
              aria-hidden
            />
            Refresh
          </Button>
        </header>

        {error ? (
          <StatusBanner tone={error.retryable ? "warning" : "failure"}>
            <p className="font-medium">{error.title}</p>
            <p className="mt-1 text-xs">{error.message}</p>
          </StatusBanner>
        ) : null}

        {breakpointView ? (
          <BreakpointWorkspace
            view={breakpointView}
            branchOverride={activeSession.branch}
            experimentSessionId={activeSession.id}
            timelineSteps={activeTimeline}
            onChanged={async () => {
              await refresh();
            }}
          />
        ) : (
          <StatusBanner tone="info">
            <p className="font-medium">Connecting to the agent run</p>
            <p className="mt-1 text-xs">
              Keep the agent command running. The execution timeline and value
              editor will appear here when Debrix receives the active attempt.
            </p>
          </StatusBanner>
        )}
      </div>
    );
  }

  return (
    <div className="mx-auto w-full min-w-0 max-w-[96rem] space-y-4 p-4 sm:p-5">
      <section
        className="rounded-lg border border-border bg-panel p-4 shadow-low"
        aria-labelledby="experiments-heading"
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 id="experiments-heading" className="text-base font-semibold text-fg">
              What do you want to test?
            </h2>
            <p className="mt-1 max-w-3xl text-xs text-muted-foreground">
              Re-run the failure unchanged, or select one or more captured
              boundaries and make decisions while the agent runs.
            </p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            disabled={refreshing}
            onClick={() => void refresh(true)}
          >
            <RefreshCw
              size={14}
              className={refreshing ? "animate-spin" : ""}
              aria-hidden
            />
            Refresh
          </Button>
        </div>
        <div className="mt-4 grid grid-cols-[repeat(auto-fit,minmax(min(100%,20rem),1fr))] gap-3">
          <button
            id="experiment-mode-baseline"
            type="button"
            disabled={busy}
            onClick={toggleBaseline}
            className={modeCardClass(baselineActive)}
            aria-expanded={baselineActive}
            aria-controls="unchanged-runs-panel"
            data-state={baselineActive ? "open" : "closed"}
          >
            <span className="flex items-start justify-between gap-3">
              <span className="flex items-center gap-2 text-sm font-semibold text-fg">
                <RotateCcw
                  size={16}
                  className={baselineActive ? "text-verify" : undefined}
                  aria-hidden
                />
                Re-run unchanged
              </span>
              <span className="flex min-h-5 items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
                {baselineActive ? (
                  <>
                    <CheckCircle2 size={13} className="text-verify" aria-hidden />
                    Open
                  </>
                ) : null}
                <ChevronDown
                  size={14}
                  className={cn(
                    "transition-transform motion-reduce:transition-none",
                    baselineActive && "rotate-180",
                  )}
                  aria-hidden
                />
              </span>
            </span>
            <span className="mt-1 block text-xs text-muted-foreground">
              Confirm the original behavior with no Debrix override.
            </span>
          </button>
          <button
            id="experiment-mode-change"
            type="button"
            disabled={busy}
            onClick={toggleSetup}
            className={modeCardClass(setupActive)}
            aria-expanded={setupActive}
            aria-controls="experiment-setup-panel"
            data-state={setupActive ? "open" : "closed"}
          >
            <span className="flex items-start justify-between gap-3">
              <span className="flex items-center gap-2 text-sm font-semibold text-fg">
                <FlaskConical
                  size={16}
                  className={setupActive ? "text-verify" : undefined}
                  aria-hidden
                />
                Try a change
              </span>
              <span className="flex min-h-5 items-center gap-1.5 text-[10px] font-medium text-muted-foreground">
                {setupActive ? (
                  <>
                    <CheckCircle2 size={13} className="text-verify" aria-hidden />
                    Open
                  </>
                ) : null}
                <ChevronDown
                  size={14}
                  className={cn(
                    "transition-transform motion-reduce:transition-none",
                    setupActive && "rotate-180",
                  )}
                  aria-hidden
                />
              </span>
            </span>
            <span className="mt-1 block text-xs text-muted-foreground">
              Pause once or many times, edit what matters, then save the result.
            </span>
          </button>
        </div>
      </section>

      {error ? (
        <StatusBanner tone={error.retryable ? "warning" : "failure"}>
          <p className="font-medium">{error.title}</p>
          <p className="mt-1 text-xs">{error.message}</p>
        </StatusBanner>
      ) : null}

      {panel === "setup" ? (
        <section
          id="experiment-setup-panel"
          className="min-w-0 rounded-lg border border-border bg-panel p-4 shadow-low"
          aria-labelledby="experiment-setup-heading"
        >
          <h2
            id="experiment-setup-heading"
            ref={setupHeadingRef}
            tabIndex={-1}
            className="w-fit rounded-sm text-sm font-semibold text-fg outline-none focus:ring-2 focus:ring-ring"
          >
            Set up the experiment
          </h2>
          <div className="mt-4 grid grid-cols-[repeat(auto-fit,minmax(min(100%,20rem),1fr))] gap-4">
            <div className="min-w-0 space-y-4">
              <div>
                <label
                  htmlFor="experiment-expected-effect"
                  className="text-xs font-medium text-fg"
                >
                  Expected effect
                </label>
                <textarea
                  id="experiment-expected-effect"
                  rows={4}
                  value={expectedEffect}
                  onChange={(event) => setExpectedEffect(event.currentTarget.value)}
                  className={`${controlClass} mt-1 resize-y`}
                  placeholder="If this value is corrected, the agent should…"
                />
              </div>
              <div>
                <label
                  htmlFor="experiment-parent"
                  className="text-xs font-medium text-fg"
                >
                  Start from
                </label>
                <select
                  id="experiment-parent"
                  value={parentBranchId ?? ""}
                  onChange={(event) =>
                    {
                      const nextParent = event.currentTarget.value
                        ? (event.currentTarget.value as BranchId)
                        : null;
                      setParentBranchId(nextParent);
                      const parent = graph?.nodes.find(
                        (node) => node.branch.id === nextParent,
                      )?.branch;
                      setExpectedEffect(
                        parent
                          ? `Continue testing: ${parent.hypothesis}`
                          : "",
                      );
                    }
                  }
                  className={`${controlClass} mt-1`}
                >
                  <option value="">Original evidence</option>
                  {graph?.nodes
                    .filter((node) => node.latestAttempt?.status === "completed")
                    .map((node) => (
                      <option key={node.branch.id} value={node.branch.id}>
                        {node.branch.title}
                      </option>
                    ))}
                </select>
                <p className="mt-1 text-[11px] text-muted-foreground">
                  Choosing a completed branch creates an intuitive nested
                  experiment without changing that branch.
                </p>
              </div>
              <details className="rounded-md border border-border bg-bg">
                <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-fg">
                  Advanced
                </summary>
                <div className="space-y-3 border-t border-border p-3">
                  <div>
                    <label htmlFor="experiment-title" className="text-xs text-fg">
                      Custom name
                    </label>
                    <input
                      id="experiment-title"
                      value={customTitle}
                      onChange={(event) => setCustomTitle(event.currentTarget.value)}
                      className={`${controlClass} mt-1`}
                      placeholder="Generated automatically"
                    />
                  </div>
                  <div>
                    <label
                      htmlFor="experiment-constants"
                      className="text-xs text-fg"
                    >
                      Experiment constants (JSON object)
                    </label>
                    <textarea
                      id="experiment-constants"
                      rows={5}
                      value={constantsJson}
                      onChange={(event) =>
                        setConstantsJson(event.currentTarget.value)
                      }
                      className={`${controlClass} mt-1 resize-y font-mono text-xs`}
                      spellCheck={false}
                    />
                    <p className="mt-1 text-[11px] text-muted-foreground">
                      Recorded comparison metadata only. Constants are not sent
                      to the agent and do not change execution.
                    </p>
                  </div>
                </div>
              </details>
            </div>
            <fieldset className="min-w-0">
              <legend className="text-xs font-medium text-fg">
                Breakpoints
              </legend>
              <p className="mt-1 text-[11px] text-muted-foreground">
                Select every place you may want to inspect or change during one
                run. Reached points pause in recorded order.
              </p>
              {!preview ? (
                <div className="mt-3 rounded-md border border-border bg-bg p-4 text-xs text-muted-foreground">
                  Loading captured boundaries…
                </div>
              ) : preview.candidates.length === 0 ? (
                <StatusBanner tone="warning" className="mt-3">
                  No editable Tool, MCP, or model boundaries were captured.
                </StatusBanner>
              ) : (
                <div className="mt-3 min-w-0 max-h-[28rem] space-y-2 overflow-y-auto pr-1">
                  {preview.candidates.map((candidate) => {
                    const key = candidateKey(candidate);
                    const selected = selectedBreakpoints.has(key);
                    return (
                      <label
                        key={key}
                        className={`flex min-w-0 cursor-pointer gap-3 overflow-hidden rounded-md border p-3 ${
                          selected
                            ? "border-primary bg-primary/5"
                            : "border-border bg-bg hover:bg-surface-hover"
                        }`}
                      >
                        <input
                          type="checkbox"
                          checked={selected}
                          onChange={() => {
                            setSelectedBreakpoints((current) => {
                              const next = new Set(current);
                              if (next.has(key)) {
                                next.delete(key);
                              } else {
                                for (const other of preview.candidates) {
                                  if (other.sequenceIndex === candidate.sequenceIndex) {
                                    next.delete(candidateKey(other));
                                  }
                                }
                                next.add(key);
                              }
                              return next;
                            });
                          }}
                          className="mt-0.5 h-4 w-4 accent-primary"
                        />
                        <span className="min-w-0 flex-1 overflow-hidden">
                          <span className="block truncate text-xs font-medium text-fg">
                            {breakpointLabel(candidate)}
                          </span>
                          <span
                            className="mt-1 block truncate font-mono text-[10px] text-muted-foreground"
                            title={candidate.preview}
                          >
                            #{candidate.sequenceIndex} · {candidate.preview}
                          </span>
                        </span>
                      </label>
                    );
                  })}
                </div>
              )}
            </fieldset>
          </div>
          <div className="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
            <p className="text-xs text-muted-foreground">
              {selectedCandidates.length}{" "}
              {selectedCandidates.length === 1
                ? "breakpoint selected"
                : "breakpoints selected"}
            </p>
            <div className="flex gap-2">
              <Button variant="ghost" onClick={() => setPanel(null)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={
                  busy ||
                  !expectedEffect.trim() ||
                  selectedCandidates.length === 0
                }
                onClick={() => void createSession()}
              >
                {busy ? "Creating experiment…" : "Create experiment"}
              </Button>
            </div>
          </div>
        </section>
      ) : null}

      {panel === "baseline" ? (
        <section
          id="unchanged-runs-panel"
          className="rounded-lg border border-border bg-panel shadow-low"
          aria-labelledby="unchanged-runs-heading"
        >
          <div className="flex items-center justify-between border-b border-border px-4 py-3">
            <div>
              <h2
                id="unchanged-runs-heading"
                className="text-sm font-semibold text-fg"
              >
                Unchanged runs
              </h2>
              <p className="mt-0.5 text-xs text-muted-foreground">
                Baseline history stays here; it is no longer a separate stage.
              </p>
            </div>
          </div>
          <FailureReproductions
            detail={detail}
            activeReplay={activeReplay}
            onReplayStateChanged={onReplayStateChanged}
            onOpenTrace={onOpenTrace}
            onOpenFailure={onOpenFailure}
            onReload={onReload}
          />
        </section>
      ) : null}

      {sessions.filter((session) => session.status !== "discarded").length ? (
        <section
          className="rounded-lg border border-border bg-panel shadow-low"
          aria-labelledby="experiment-sessions-heading"
        >
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
            <div>
              <h2 id="experiment-sessions-heading" className="text-sm font-semibold text-fg">
                Experiment sessions
              </h2>
              <p className="mt-0.5 text-xs text-muted-foreground">
                Completed drafts survive restart until you create a branch or
                discard them.
              </p>
            </div>
          </div>
          <div className="grid min-h-0 md:grid-cols-[18rem_minmax(0,1fr)]">
            <div className="border-b border-border p-2 md:border-b-0 md:border-r">
              {sessions
                .filter((session) => session.status !== "discarded")
                .map((session) => (
                  <button
                    key={session.id}
                    type="button"
                    onClick={() => setSelectedSessionId(session.id)}
                    className={`mb-1 w-full rounded-md border p-3 text-left ${
                      selectedSession?.id === session.id
                        ? "border-border-strong bg-surface-active"
                        : "border-transparent hover:bg-surface-hover"
                    }`}
                    aria-current={
                      selectedSession?.id === session.id ? "true" : undefined
                    }
                  >
                    <span className="flex items-center justify-between gap-2">
                      <span className="truncate text-xs font-medium text-fg">
                        {session.branch.title}
                      </span>
                      <Badge tone={statusTone(session.status)}>
                        {statusLabel(session.status)}
                      </Badge>
                    </span>
                    <span className="mt-1 block text-[10px] text-muted-foreground">
                      {session.selectedBreakpointCount} selected ·{" "}
                      {session.editedBreakpointCount} edited
                    </span>
                  </button>
                ))}
            </div>
            {selectedSession ? (
              <div className="min-w-0 p-4">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div>
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge tone={statusTone(selectedSession.status)}>
                        {statusLabel(selectedSession.status)}
                      </Badge>
                      <span className="font-mono text-[10px] text-muted-foreground">
                        {selectedSession.id}
                      </span>
                    </div>
                    <h3 className="mt-2 text-sm font-semibold text-fg">
                      {selectedSession.branch.title}
                    </h3>
                    <p className="mt-1 text-xs text-muted-foreground">
                      Expected: {selectedSession.expectedEffect}
                    </p>
                    <p className="mt-1 text-[10px] text-muted-foreground">
                      Updated {formatTime(selectedSession.updatedAt)}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {selectedSession.latestAttempt?.resultTraceId ? (
                      <Button
                        onClick={() => openSessionResult(selectedSession)}
                      >
                        <ExternalLink size={14} aria-hidden />
                        View result trace
                      </Button>
                    ) : null}
                    {["draft", "cancelled", "failed"].includes(
                      selectedSession.status,
                    ) ? (
                      <Button
                        variant="primary"
                        disabled={armingSessionId !== null}
                        aria-busy={armingSessionId === selectedSession.id}
                        onClick={() => void arm(selectedSession)}
                      >
                        <Play size={14} aria-hidden />
                        {armingSessionId === selectedSession.id
                          ? "Arming…"
                          : "Arm and run"}
                      </Button>
                    ) : null}
                    {selectedSession.status === "completed" &&
                    selectedSession.editedBreakpointCount > 0 ? (
                      <Button
                        variant="primary"
                        disabled={busy}
                        onClick={() => void promote(selectedSession)}
                      >
                        <GitBranch size={14} aria-hidden />
                        {busy ? "Creating branch…" : "Create branch"}
                      </Button>
                    ) : null}
                    {selectedSession.status === "promoted" ? (
                      <Button
                        onClick={() => openSetup(selectedSession.branch.id)}
                      >
                        <FlaskConical size={14} aria-hidden />
                        Try another change
                      </Button>
                    ) : null}
                    {!isRunning(selectedSession) &&
                    selectedSession.status !== "promoted" ? (
                      <Button
                        variant="ghost"
                        disabled={busy || armingSessionId !== null}
                        onClick={() => void discard(selectedSession)}
                      >
                        <Trash2 size={14} aria-hidden />
                        {busy ? "Discarding…" : "Discard"}
                      </Button>
                    ) : null}
                  </div>
                </div>

                {sessionActionError?.sessionId === selectedSession.id ? (
                  <StatusBanner
                    tone={
                      sessionActionError.error.retryable ? "warning" : "failure"
                    }
                    className="mt-4"
                  >
                    <p className="font-medium">
                      {sessionActionError.error.title}
                    </p>
                    <p className="mt-1 text-xs">
                      {sessionActionError.error.message}
                    </p>
                    {sessionActionError.verificationActive ? (
                      <Button
                        size="sm"
                        className="mt-3"
                        onClick={onOpenVerification}
                      >
                        Open Verify fix
                      </Button>
                    ) : null}
                  </StatusBanner>
                ) : null}

                {selectedSession.status === "armed" ? (
                  <StatusBanner tone="info" className="mt-4">
                    <p className="font-medium">Run your existing agent command</p>
                    <p className="mt-1 text-xs">
                      No experiment environment bindings are needed. The
                      connected SDK will pause at the first selected boundary.
                    </p>
                  </StatusBanner>
                ) : null}

                {selectedSession.status === "completed" &&
                selectedSession.editedBreakpointCount === 0 ? (
                  <StatusBanner tone="success" className="mt-4">
                    <p className="font-medium">Saved as an unchanged reproduction</p>
                    <p className="mt-1 text-xs">
                      No edits were applied, so Debrix will not create a
                      misleading branch.
                    </p>
                  </StatusBanner>
                ) : null}

                {["completed", "promoted"].includes(selectedSession.status) ? (
                  <div className="mt-4">
                    <div className="mb-4 rounded-md border border-border bg-bg p-3">
                      <p className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
                        Execution outcome
                      </p>
                      <p className="mt-1 text-xs text-fg">
                        {selectedSession.latestAttempt?.status === "completed"
                          ? "Completed"
                          : statusLabel(selectedSession.status)}
                      </p>
                    </div>
                    <h4 className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                      Breakpoint summary
                    </h4>
                    <ol className="mt-2 space-y-2">
                      {selectedSession.branch.boundaryRules
                        .filter((rule) => rule.role === "selected")
                        .map((rule) => {
                          const intervention =
                            selectedSession.interventions.find(
                              (value) => value.boundaryRuleId === rule.id,
                            );
                          const skipped =
                            selectedSession.skippedBoundaryRuleIds.includes(rule.id);
                          const state = skipped
                            ? "Skipped"
                            : intervention?.changed
                              ? "Edited"
                              : "Unchanged";
                          return (
                            <li
                              key={rule.id}
                              className="flex items-start justify-between gap-3 rounded-md border border-border bg-bg p-3"
                            >
                              <div>
                                <p className="text-xs font-medium text-fg">
                                  {rule.operationName} · {rule.boundaryKind}
                                </p>
                                <p className="mt-0.5 font-mono text-[10px] text-muted-foreground">
                                  sequence {rule.sequenceIndex}
                                </p>
                              </div>
                              <Badge
                                tone={
                                  state === "Edited"
                                    ? "edited"
                                    : state === "Skipped"
                                      ? "neutral"
                                      : "recorded"
                                }
                              >
                                {state}
                              </Badge>
                            </li>
                          );
                        })}
                    </ol>
                    {selectedSession.status === "promoted" ? (
                      <p className="mt-3 text-xs text-muted-foreground">
                        {selectedSession.editedBreakpointCount === 1
                          ? "Controlled branch · 1 intervention"
                          : `Compound branch · ${selectedSession.editedBreakpointCount} interventions. The result reflects the combined edits; no single-variable causal claim is made.`}
                      </p>
                    ) : null}
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>
        </section>
      ) : null}

      <section className="rounded-lg border border-border bg-panel shadow-low">
        <button
          type="button"
          onClick={() =>
            setPanel((current) => (current === "branches" ? null : "branches"))
          }
          className="flex w-full items-center justify-between gap-3 px-4 py-3 text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
          aria-expanded={panel === "branches"}
        >
          <span>
            <span className="flex items-center gap-2 text-sm font-semibold text-fg">
              <GitBranch size={15} aria-hidden />
              Saved branch lineage
            </span>
            <span className="mt-0.5 block text-xs text-muted-foreground">
              Immutable controlled and compound results, including nested work.
            </span>
          </span>
          <ChevronDown
            size={16}
            className={`text-muted-foreground transition-transform ${
              panel === "branches" ? "rotate-180" : ""
            }`}
            aria-hidden
          />
        </button>
        {panel === "branches" ? (
          <div className="border-t border-border">
            <FailureBranches
              detail={detail}
              targetBranchId={targetBranchId}
              targetOccurrenceId={targetOccurrenceId}
              onOpenTrace={onOpenTrace}
              onReload={onReload}
              onTryAnotherChange={(branchId) => openSetup(branchId)}
            />
          </div>
        ) : null}
      </section>
    </div>
  );
}
