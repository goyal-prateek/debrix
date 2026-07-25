import { invoke } from "@tauri-apps/api/core";
import {
  ExternalLink,
  Play,
  RefreshCw,
  Square,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  awaitsResultIngestion,
  mergeReproductionAttempts,
  reproductionStatusLabel,
  reproductionStatusTone,
} from "../lib/failureReproduction";
import {
  coerceFailureServiceError,
  isFailureId,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import type {
  AppSettings,
  FailureDetail,
  FailureId,
  FailureReproductionAttempt,
  FailureReproductionPreview,
  FailureReproductionPreviewEntry,
  ReplayMode,
  ReplaySession,
} from "../lib/types";
import { ReplayArmModal } from "./ReplayArmModal";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  detail: FailureDetail;
  activeReplay: ReplaySession | null;
  onReplayStateChanged: () => Promise<void>;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onOpenFailure: (failureId: FailureId) => void;
  onReload: () => Promise<FailureDetail>;
};

function formatTime(value: string | null): string {
  if (!value) return "Not started";
  const parsed = new Date(value);
  return Number.isNaN(parsed.valueOf()) ? value : parsed.toLocaleString();
}

function safeError(value: unknown): FailureErrorPresentation {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
}

export function FailureReproductions({
  detail,
  activeReplay,
  onReplayStateChanged,
  onOpenTrace,
  onOpenFailure,
  onReload,
}: Props) {
  const failureId = detail.failure.id;
  const [attempts, setAttempts] = useState(detail.reproductions);
  const [armOpen, setArmOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);
  const [advancedReplayEnabled, setAdvancedReplayEnabled] = useState(true);
  const [hasLlmTape, setHasLlmTape] = useState(false);
  const [llmEntries, setLlmEntries] = useState<
    FailureReproductionPreviewEntry[]
  >([]);
  const requestRef = useRef(0);

  useEffect(() => {
    setAttempts(detail.reproductions);
    setError(null);
  }, [detail.failure.id, detail.reproductions]);

  const refresh = useCallback(async (announce = false) => {
    const request = ++requestRef.current;
    if (announce) setRefreshing(true);
    try {
      const value = await invoke<FailureReproductionAttempt[]>(
        "list_failure_reproductions",
        { failureId },
      );
      if (request !== requestRef.current) return;
      setAttempts(value);
      setError(null);
    } catch (value) {
      if (request === requestRef.current) setError(safeError(value));
    } finally {
      if (request === requestRef.current) setRefreshing(false);
    }
  }, [failureId]);

  useEffect(() => {
    void refresh();
  }, [activeReplay?.id, activeReplay?.updatedAt, refresh]);

  const waitingForResult = attempts.some(awaitsResultIngestion);
  useEffect(() => {
    if (!waitingForResult) return;
    const timer = window.setInterval(() => void refresh(), 2_000);
    return () => window.clearInterval(timer);
  }, [refresh, waitingForResult]);

  useEffect(() => {
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  const activeHere =
    activeReplay?.failureId === failureId &&
    (activeReplay.status === "armed" || activeReplay.status === "running")
      ? activeReplay
      : null;
  const activeElsewhere =
    activeReplay &&
    (activeReplay.status === "armed" || activeReplay.status === "running") &&
    activeReplay.failureId !== failureId
      ? activeReplay
      : null;

  const openArm = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const settings = await invoke<AppSettings>("get_app_settings");
      setAdvancedReplayEnabled(settings.advancedReplayEnabled ?? true);
      await invoke<FailureReproductionPreview>(
        "preview_failure_reproduction",
        { input: { failureId, mode: "tools_only" } },
      );
      if (settings.advancedReplayEnabled ?? true) {
        const llm = await invoke<FailureReproductionPreview>(
          "preview_failure_reproduction",
          { input: { failureId, mode: "with_llm" } },
        ).catch(() => null);
        setHasLlmTape(Boolean(llm?.llmTotal));
        setLlmEntries(
          llm?.entries.filter((entry) => entry.kind === "llm") ?? [],
        );
      } else {
        setHasLlmTape(false);
        setLlmEntries([]);
      }
      setArmOpen(true);
    } catch (value) {
      setError(safeError(value));
    } finally {
      setBusy(false);
    }
  }, [failureId]);

  const loadLlmPreview = useCallback(async () => {
    if (llmEntries.length > 0) return;
    setBusy(true);
    try {
      const preview = await invoke<FailureReproductionPreview>(
        "preview_failure_reproduction",
        { input: { failureId, mode: "with_llm" } },
      );
      setHasLlmTape(preview.llmTotal > 0);
      setLlmEntries(
        preview.entries.filter((entry) => entry.kind === "llm"),
      );
    } catch (value) {
      setError(safeError(value));
    } finally {
      setBusy(false);
    }
  }, [failureId, llmEntries.length]);

  const start = useCallback(
    async (mode: ReplayMode, llmEnabledSpanIds: string[] | null) => {
      setBusy(true);
      setError(null);
      try {
        const attempt = await invoke<FailureReproductionAttempt>(
          "start_failure_reproduction",
          {
            input: {
              failureId,
              mode,
              llmEnabledSpanIds,
            },
          },
        );
        setAttempts((current) =>
          mergeReproductionAttempts(current, [attempt]),
        );
        setArmOpen(false);
        setLlmEntries([]);
        await onReplayStateChanged();
        await onReload();
      } catch (value) {
        setError(safeError(value));
      } finally {
        setBusy(false);
      }
    },
    [failureId, onReload, onReplayStateChanged],
  );

  const cancel = useCallback(async () => {
    if (!activeHere) return;
    setBusy(true);
    setError(null);
    try {
      const attempt = await invoke<FailureReproductionAttempt>(
        "cancel_failure_reproduction",
        {
          input: {
            failureId,
            replaySessionId: activeHere.id,
          },
        },
      );
      setAttempts((current) =>
        mergeReproductionAttempts(current, [attempt]),
      );
      await onReplayStateChanged();
      await onReload();
    } catch (value) {
      setError(safeError(value));
    } finally {
      setBusy(false);
    }
  }, [activeHere, failureId, onReload, onReplayStateChanged]);

  const history = useMemo(
    () =>
      [...attempts].sort(
        (left, right) =>
          right.createdAt.localeCompare(left.createdAt) ||
          right.replaySessionId.localeCompare(left.replaySessionId),
      ),
    [attempts],
  );

  return (
    <section
      className="min-h-0 flex-1 overflow-auto bg-bg px-4 py-4 sm:px-5"
      aria-label="Failure reproductions"
    >
      <div className="mx-auto max-w-4xl space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold text-fg">
              Reproduction history
            </h2>
            <p className="mt-1 max-w-2xl text-xs leading-5 text-muted-foreground">
              Arm replay from the frozen Failure evidence, then run your
              existing agent normally. Completion means the recorded tape was
              consumed; it does not verify a fix.
            </p>
          </div>
          <div className="flex gap-2">
            <Button
              size="sm"
              variant="ghost"
              disabled={refreshing}
              onClick={() => void refresh(true)}
            >
              <RefreshCw
                size={14}
                aria-hidden
                className={refreshing ? "animate-spin" : ""}
              />
              Refresh
            </Button>
            <Button
              size="sm"
              disabled={busy || Boolean(activeReplay)}
              onClick={() => void openArm()}
            >
              <Play size={14} aria-hidden />
              Start reproduction
            </Button>
          </div>
        </div>

        {error ? (
          <StatusBanner tone={error.retryable ? "warning" : "failure"}>
            <p className="font-medium">{error.title}</p>
            <p className="mt-1 text-xs">{error.message}</p>
            {error.retryable ? (
              <Button
                size="sm"
                variant="ghost"
                className="mt-2"
                onClick={() => void refresh(true)}
              >
                Retry
              </Button>
            ) : null}
          </StatusBanner>
        ) : null}

        {activeElsewhere ? (
          <StatusBanner tone="warning">
            <p className="font-medium">Another replay is active</p>
            <p className="mt-1 text-xs">
              {activeElsewhere.failureId
                ? `Failure-owned replay ${activeElsewhere.id} is ${activeElsewhere.status}.`
                : `Standalone replay ${activeElsewhere.id} is ${activeElsewhere.status}.`}{" "}
              Open its context to cancel it; Debrix will not replace it.
            </p>
            <Button
              size="sm"
              variant="ghost"
              className="mt-2"
              onClick={() => {
                if (
                  activeElsewhere.failureId &&
                  isFailureId(activeElsewhere.failureId)
                ) {
                  onOpenFailure(activeElsewhere.failureId);
                } else {
                  onOpenTrace(activeElsewhere.sourceTraceId, null);
                }
              }}
            >
              Open owning context
            </Button>
          </StatusBanner>
        ) : null}

        {activeHere ? (
          <div className="rounded border border-live/35 bg-live/5 p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <div className="flex items-center gap-2">
                  <Badge
                    tone={activeHere.status === "armed" ? "warning" : "live"}
                  >
                    {activeHere.status === "armed" ? "Armed" : "Running"}
                  </Badge>
                  <span className="font-mono text-[11px] text-muted-foreground">
                    {activeHere.id}
                  </span>
                </div>
                <p className="mt-2 text-sm font-medium text-fg">
                  Run the existing agent normally
                </p>
                <p className="mt-1 text-xs text-muted-foreground">
                  Consumed {activeHere.consumed} of {activeHere.tapeLen} tape
                  entries
                  {activeHere.mode === "with_llm"
                    ? ` · LLM ${activeHere.llmPinned ?? 0}/${activeHere.llmTotal ?? 0}`
                    : ""}
                </p>
              </div>
              <Button
                size="sm"
                variant="secondary"
                disabled={busy}
                onClick={() => void cancel()}
              >
                <Square size={13} aria-hidden />
                Cancel
              </Button>
            </div>
            <div
              className="mt-3 h-1.5 overflow-hidden rounded-full bg-muted"
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={activeHere.tapeLen}
              aria-valuenow={activeHere.consumed}
            >
              <div
                className="h-full bg-live"
                style={{
                  width: `${Math.min(
                    100,
                    (activeHere.consumed / Math.max(1, activeHere.tapeLen)) *
                      100,
                  )}%`,
                }}
              />
            </div>
          </div>
        ) : null}

        <div>
          <h3 className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
            Attempts
          </h3>
          {history.length === 0 ? (
            <div className="mt-2 rounded border border-dashed border-border p-6 text-center">
              <p className="text-sm font-medium text-fg">
                No reproductions yet
              </p>
              <p className="mt-1 text-xs text-muted-foreground">
                Start one when you are ready to run the agent against this
                Failure’s recorded outputs.
              </p>
            </div>
          ) : (
            <ol className="mt-2 space-y-2">
              {history.map((attempt) => (
                <li
                  key={attempt.replaySessionId}
                  className="rounded border border-border bg-panel p-3"
                >
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <Badge tone={reproductionStatusTone(attempt.status)}>
                          {reproductionStatusLabel(attempt.status)}
                        </Badge>
                        <span className="text-xs font-medium text-fg">
                          {attempt.mode === "with_llm"
                            ? "Tools + LLM"
                            : "Tools only"}
                        </span>
                        <span className="font-mono text-[10px] text-muted-foreground">
                          {attempt.consumed}/{attempt.tapeLen}
                        </span>
                      </div>
                      <p className="mt-2 text-[11px] text-muted-foreground">
                        Armed {formatTime(attempt.createdAt)}
                        {attempt.startedAt
                          ? ` · Started ${formatTime(attempt.startedAt)}`
                          : ""}
                        {attempt.completedAt
                          ? ` · Ended ${formatTime(attempt.completedAt)}`
                          : ""}
                      </p>
                      {attempt.failureMessage ? (
                        <p className="mt-2 text-xs text-danger-fg">
                          {attempt.failureCode
                            ? `${attempt.failureCode}: `
                            : ""}
                          {attempt.failureMessage}
                        </p>
                      ) : null}
                      {attempt.statusComparison?.summary ? (
                        <p className="mt-2 text-xs text-muted-foreground">
                          {attempt.statusComparison.summary}
                        </p>
                      ) : null}
                    </div>
                    {attempt.resultTraceId ? (
                      attempt.resultTraceAvailable ? (
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() =>
                            onOpenTrace(
                              attempt.resultTraceId!,
                              attempt.resultTraceStartedAtNs,
                            )
                          }
                        >
                          Open result trace
                          <ExternalLink size={13} aria-hidden />
                        </Button>
                      ) : (
                        <span className="text-[11px] text-muted-foreground">
                          {attempt.status === "completed"
                            ? attempt.resultWasAvailable
                              ? "Result trace unavailable"
                              : "Waiting for result trace"
                            : "Result trace unavailable"}
                        </span>
                      )
                    ) : (
                      <span className="text-[11px] text-muted-foreground">
                        No result trace
                      </span>
                    )}
                  </div>
                </li>
              ))}
            </ol>
          )}
        </div>
      </div>

      <p className="sr-only" aria-live="polite">
        {busy ? "Saving reproduction state" : "Reproduction state ready"}
      </p>

      <ReplayArmModal
        open={armOpen}
        hasLlmTape={hasLlmTape}
        advancedReplayEnabled={advancedReplayEnabled}
        loading={busy}
        llmEntries={llmEntries}
        title="Start Failure reproduction"
        description="Debrix will arm a tape built only from this Failure’s frozen evidence. Run your existing agent normally after arming."
        confirmLabel="Start reproduction"
        onClose={() => {
          if (!busy) {
            setArmOpen(false);
            setLlmEntries([]);
          }
        }}
        onConfirm={(mode, ids) => void start(mode, ids)}
        onLoadLlmPreview={loadLlmPreview}
      />
    </section>
  );
}
