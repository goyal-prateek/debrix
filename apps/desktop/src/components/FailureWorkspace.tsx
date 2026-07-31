import { invoke } from "@tauri-apps/api/core";
import {
  BookOpen,
  Check,
  Copy,
  ExternalLink,
  FlaskConical,
  PanelRightOpen,
  RotateCcw,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import {
  canonicalFailureSpanId,
  failureEvidenceTiming,
  failureEvidenceToSpanDetail,
  failureEvidenceToSpanRows,
  failureWorkspaceLayout,
} from "../lib/failureEvidence";
import { evidenceStatePresentation } from "../lib/failureStatePresentation";
import { formatClockNs, formatDurationNs } from "../lib/time";
import { nextTabForKey } from "../lib/keyboardTabs";
import type {
  FailureDetail,
  FailureId,
  FailurePayloadChunk,
  FailureStatus,
  ReplaySession,
} from "../lib/types";
import type {
  FailureExperimentSection,
  FailureWorkspaceView,
} from "../app/router";
import { useElementWidth } from "../lib/useElementWidth";
import { FailureAudit } from "./FailureAudit";
import { FailureExperiments } from "./FailureExperiments";
import { FailureStateSummary } from "./FailureStateSummary";
import { FailureVerification } from "./FailureVerification";
import { InvestigationDrawer } from "./InvestigationDrawer";
import { InspectorDrawer } from "./InspectorDrawer";
import { SpanDetail } from "./SpanDetail";
import { Waterfall } from "./Waterfall";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  detail: FailureDetail;
  view: FailureWorkspaceView;
  investigationOpen?: boolean;
  experimentSection?: FailureExperimentSection;
  branchId?: string;
  occurrenceId?: string;
  onViewChange: (view: FailureWorkspaceView) => void;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onEvidenceError: (error: unknown) => void;
  onBeforeLeave: () => Promise<boolean>;
  onDetailChange: (detail: FailureDetail) => void;
  onReload: () => Promise<FailureDetail>;
  activeReplay: ReplaySession | null;
  onReplayStateChanged: () => Promise<void>;
  onOpenFailure: (failureId: FailureId) => void;
  registerBeforeLeave: (guard: (() => Promise<boolean>) | null) => void;
};

const FAILURE_WORKSPACE_TABS = [
  "evidence",
  "experiments",
  "verification",
  "audit",
] as const satisfies readonly FailureWorkspaceView[];

type FailureWorkspaceTabsProps = {
  view: FailureWorkspaceView;
  onActivate: (
    view: FailureWorkspaceView,
    focusTab?: boolean,
    resetExperimentSection?: boolean,
  ) => void;
};

function failureTabId(view: FailureWorkspaceView): string {
  return `failure-tab-${view}`;
}

function failurePanelId(view: FailureWorkspaceView): string {
  return `failure-panel-${view}`;
}

export function FailureWorkspaceTabs({
  view,
  onActivate,
}: FailureWorkspaceTabsProps) {
  const handleKeyDown = (
    event: KeyboardEvent<HTMLButtonElement>,
    current: FailureWorkspaceView,
  ) => {
    const next = nextTabForKey(FAILURE_WORKSPACE_TABS, current, event.key);
    if (!next) return;
    event.preventDefault();
    onActivate(next, true);
  };

  return (
    <div
      className="flex border-t border-border px-4"
      role="tablist"
      aria-label="Failure workspace views"
    >
      {FAILURE_WORKSPACE_TABS.map((tab) => (
        <button
          aria-controls={failurePanelId(tab)}
          key={tab}
          id={failureTabId(tab)}
          type="button"
          role="tab"
          aria-selected={view === tab}
          tabIndex={view === tab ? 0 : -1}
          onClick={() => onActivate(tab)}
          onKeyDown={(event) => handleKeyDown(event, tab)}
          className={`border-b-2 px-3 py-2 text-xs font-medium ${
            view === tab
              ? "border-primary text-fg"
              : "border-transparent text-muted-foreground hover:text-fg"
          }`}
        >
          {tab === "evidence"
            ? "Evidence"
            : tab === "experiments"
              ? "Experiments"
              : tab === "verification"
                ? "Verify fix"
                : "Audit"}
        </button>
      ))}
    </div>
  );
}

function label(value: string): string {
  return value
    .replace(/_/g, " ")
    .replace(/^./, (letter: string) => letter.toUpperCase());
}

function formatCapturedAt(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.valueOf()) ? value : date.toLocaleString();
}

function statusTone(
  status: FailureStatus,
): "failed" | "warning" | "neutral" | "verified" {
  if (status === "investigating") return "failed";
  if (status === "paused") return "warning";
  if (status === "fixed") return "verified";
  return "neutral";
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Clipboard access can be unavailable in restricted desktop contexts.
  }
}

export function FailureWorkspace({
  detail,
  view,
  investigationOpen,
  experimentSection,
  branchId,
  occurrenceId,
  onViewChange,
  onOpenTrace,
  onEvidenceError,
  onBeforeLeave,
  onDetailChange,
  onReload,
  activeReplay,
  onReplayStateChanged,
  onOpenFailure,
  registerBeforeLeave,
}: Props) {
  const { failure, snapshot } = detail;
  const [containerRef, width] = useElementWidth<HTMLDivElement>();
  const layout = failureWorkspaceLayout(width);
  const spans = useMemo(() => failureEvidenceToSpanRows(snapshot), [snapshot]);
  const timing = useMemo(() => failureEvidenceTiming(snapshot), [snapshot]);
  const [selectedSpanId, setSelectedSpanId] = useState<string | null>(() =>
    canonicalFailureSpanId(snapshot.spans),
  );
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [investigationDrawerOpen, setInvestigationDrawerOpen] = useState(
    investigationOpen ?? false,
  );
  const [requestedExperimentSection, setRequestedExperimentSection] = useState<
    FailureExperimentSection | "setup" | undefined
  >(experimentSection);
  const [digestCopied, setDigestCopied] = useState(false);
  const copiedTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    setSelectedSpanId(canonicalFailureSpanId(snapshot.spans));
    setInspectorOpen(false);
  }, [failure.id, snapshot.spans]);

  useEffect(() => {
    if (investigationOpen) setInvestigationDrawerOpen(true);
  }, [investigationOpen]);

  useEffect(
    () => () => {
      if (copiedTimer.current) clearTimeout(copiedTimer.current);
    },
    [],
  );

  const selectedDetail = useMemo(
    () =>
      selectedSpanId
        ? failureEvidenceToSpanDetail(snapshot, selectedSpanId)
        : null,
    [selectedSpanId, snapshot],
  );

  const loadPayload = useCallback(
    (blobRef: string, offset: number, limit: number) =>
      invoke<FailurePayloadChunk>("get_failure_payload_chunk", {
        failureId: failure.id,
        blobRef,
        offset,
        limit,
      }),
    [failure.id],
  );

  const selectSpan = (spanId: string) => {
    setSelectedSpanId(spanId);
    if (!layout.dockInspector) setInspectorOpen(true);
  };
  const failureSignal = snapshot.trace.hasOtelError
    ? "OTel error"
    : snapshot.trace.manualFailed
      ? "Manually marked failed"
      : "Unavailable";
  const counts = [
    ["Spans", snapshot.summary.spanCount],
    ["Attributes", snapshot.summary.attributeCount],
    ["Events", snapshot.summary.eventCount],
    ["Payloads", snapshot.summary.payloadCount],
  ] as const;
  const activateView = (
    nextView: FailureWorkspaceView,
    focusTab = false,
    resetExperimentSection = true,
  ) => {
    const focus = () => {
      if (focusTab) {
        requestAnimationFrame(() => {
          document.getElementById(failureTabId(nextView))?.focus();
        });
      }
    };
    if (nextView === view) {
      focus();
      return;
    }
    void onBeforeLeave().then((ready) => {
      if (!ready) return;
      if (nextView === "experiments" && resetExperimentSection) {
        setRequestedExperimentSection(undefined);
      }
      onViewChange(nextView);
      focus();
    });
  };
  return (
    <div
      ref={containerRef}
      className="flex h-full min-h-0 flex-1 flex-col overflow-hidden bg-bg"
    >
      <header className="shrink-0 border-b border-border bg-panel">
        <div className="flex flex-wrap items-start justify-between gap-3 px-4 py-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono text-[11px] text-muted-foreground">
                Failure #{failure.displayNumber}
              </span>
              <Badge tone={statusTone(failure.status)}>
                {label(failure.status)}
              </Badge>
              <Badge tone="recorded">Recorded evidence</Badge>
              <Badge
                tone={
                  snapshot.summary.completeness === "partial"
                    ? "warning"
                    : "neutral"
                }
              >
                {label(snapshot.summary.completeness)} evidence
              </Badge>
            </div>
            <h1 className="mt-1 truncate text-base font-semibold text-fg">
              {failure.title}
            </h1>
            <p className="mt-1 text-xs text-muted-foreground">
              {failure.ownerLabel ?? "Unassigned"} · Outcome:{" "}
              {label(failure.outcomeContractState)} · Captured{" "}
              {formatCapturedAt(snapshot.summary.capturedAt)}
            </p>
          </div>
          <div className="ml-auto flex shrink-0 flex-wrap items-center justify-end gap-2">
            <Button
              size="sm"
              onClick={() => {
                void onBeforeLeave().then((ready) => {
                  if (ready) {
                    onOpenTrace(
                      snapshot.summary.sourceTraceId,
                      snapshot.trace.startedAtNs,
                    );
                  }
                });
              }}
            >
              Open source trace
              <ExternalLink size={14} aria-hidden />
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setInvestigationDrawerOpen(true)}
            >
              <BookOpen size={14} aria-hidden />
              Investigation
            </Button>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-border px-4 py-2 text-[11px] text-muted-foreground">
          <span className="min-w-0" title={snapshot.summary.sourceTraceId}>
            Source{" "}
            <strong className="font-mono font-medium text-fg">
              {snapshot.summary.sourceTraceId.slice(0, 8)}…
              {snapshot.summary.sourceTraceId.slice(-6)}
            </strong>
          </span>
          {counts.map(([name, value]) => (
            <span key={name}>
              {name}{" "}
              <strong className="font-mono font-medium text-fg">{value}</strong>
            </span>
          ))}
          <button
            type="button"
            onClick={() => {
              void copyText(snapshot.summary.digestSha256);
              setDigestCopied(true);
              if (copiedTimer.current) clearTimeout(copiedTimer.current);
              copiedTimer.current = setTimeout(
                () => setDigestCopied(false),
                1_500,
              );
            }}
            className="ml-auto inline-flex min-w-0 items-center gap-1 rounded px-1.5 py-1 font-mono hover:bg-surface-hover hover:text-fg"
            title={snapshot.summary.digestSha256}
          >
            <span className="truncate">
              sha256:{snapshot.summary.digestSha256.slice(0, 12)}…
            </span>
            {digestCopied ? (
              <Check size={12} aria-hidden />
            ) : (
              <Copy size={12} aria-hidden />
            )}
            <span className="sr-only">
              {digestCopied ? "Digest copied" : "Copy evidence digest"}
            </span>
          </button>
        </div>
        {snapshot.summary.completeness === "partial" ? (
          <div className="border-t border-border px-4 py-2">
            <StatusBanner tone="warning">
              <p className="font-medium">
                This Failure contains partial recorded evidence.
              </p>
              <ul className="mt-1 flex flex-wrap gap-x-3 gap-y-1 font-mono text-[11px]">
                {snapshot.summary.partialReasons.map((reason) => (
                  <li key={reason}>{reason}</li>
                ))}
              </ul>
            </StatusBanner>
          </div>
        ) : null}
        <FailureWorkspaceTabs view={view} onActivate={activateView} />
      </header>

      {view === "audit" ? (
        <div
          aria-labelledby={failureTabId("audit")}
          className="min-h-0 flex-1 overflow-y-auto bg-bg outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          id={failurePanelId("audit")}
          role="tabpanel"
          tabIndex={0}
        >
          <FailureAudit failureId={failure.id} />
        </div>
      ) : view === "verification" ? (
        <div
          aria-labelledby={failureTabId("verification")}
          className="min-h-0 flex-1 overscroll-contain overflow-y-auto bg-bg outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          data-verification-scroll-container
          id={failurePanelId("verification")}
          role="tabpanel"
          tabIndex={0}
        >
          <div className="mx-auto max-w-[96rem] p-4 sm:p-5">
            <FailureVerification
              detail={detail}
              onReload={onReload}
              onOpenBranches={() => onViewChange("experiments")}
            />
          </div>
        </div>
      ) : view === "experiments" ? (
        <div
          aria-labelledby={failureTabId("experiments")}
          className="min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto bg-bg outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          id={failurePanelId("experiments")}
          role="tabpanel"
          tabIndex={0}
        >
          <FailureExperiments
            detail={detail}
            initialSection={requestedExperimentSection ?? experimentSection}
            targetBranchId={branchId}
            targetOccurrenceId={occurrenceId}
            activeReplay={activeReplay}
            onReplayStateChanged={onReplayStateChanged}
            onOpenTrace={onOpenTrace}
            onOpenFailure={onOpenFailure}
            onOpenVerification={() => onViewChange("verification")}
            onReload={onReload}
          />
        </div>
      ) : (
        <div
          aria-labelledby={failureTabId("evidence")}
          className="flex min-h-0 flex-1 flex-col outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          id={failurePanelId("evidence")}
          role="tabpanel"
          tabIndex={0}
        >
          <div className="shrink-0 border-b border-border bg-bg px-4 py-3">
            <FailureStateSummary
              headingId="evidence-state-heading"
              state={evidenceStatePresentation(snapshot.summary.completeness)}
            />
          </div>
          <section
            className="shrink-0 border-b border-border bg-panel px-4 py-3"
            aria-labelledby="evidence-next-action-heading"
          >
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <p className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                  Recommended next action
                </p>
                <h2
                  id="evidence-next-action-heading"
                  className="mt-0.5 text-sm font-semibold text-fg"
                >
                  Confirm the failure or test the smallest plausible change
                </h2>
                <p className="mt-1 text-xs text-muted-foreground">
                  The frozen trace below is the source of truth for every
                  reproduction and experiment.
                </p>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  onClick={() => {
                    setRequestedExperimentSection("baseline");
                    activateView("experiments", false, false);
                  }}
                >
                  <RotateCcw size={14} aria-hidden />
                  Re-run unchanged
                </Button>
                <Button
                  variant="primary"
                  onClick={() => {
                    setRequestedExperimentSection("setup");
                    activateView("experiments", false, false);
                  }}
                >
                  <FlaskConical size={14} aria-hidden />
                  Try a change
                </Button>
              </div>
            </div>
          </section>
          {!layout.showRail ? (
            <div className="flex shrink-0 items-center justify-between border-b border-border bg-panel px-3 py-2">
              <div>
                <p className="text-xs font-medium text-fg">Original</p>
                <p className="text-[10px] text-muted-foreground">
                  Recorded · {failureSignal}
                </p>
              </div>
              {!layout.dockInspector && selectedDetail ? (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setInspectorOpen(true)}
                >
                  <PanelRightOpen size={14} aria-hidden />
                  Evidence
                </Button>
              ) : null}
            </div>
          ) : null}

          <div className="flex min-h-0 flex-1">
            {layout.showRail ? (
              <aside
                className="w-48 shrink-0 border-r border-border bg-panel p-3"
                aria-label="Investigation evidence"
              >
                <p className="mb-2 text-[10px] uppercase tracking-wider text-muted-foreground">
                  Investigation
                </p>
                <button
                  type="button"
                  aria-current="true"
                  className="w-full rounded border border-border-strong bg-surface-active p-3 text-left"
                >
                  <span className="block text-sm font-medium text-fg">
                    Original
                  </span>
                  <Badge tone="recorded" className="mt-2">
                    Recorded
                  </Badge>
                  <dl className="mt-3 space-y-2 text-[10px] text-muted-foreground">
                    <div>
                      <dt className="uppercase tracking-wider">Source</dt>
                      <dd
                        className="mt-0.5 truncate font-mono text-fg"
                        title={snapshot.trace.traceId}
                      >
                        {snapshot.trace.traceId}
                      </dd>
                    </div>
                    <div>
                      <dt className="uppercase tracking-wider">Captured</dt>
                      <dd className="mt-0.5 text-fg">
                        {formatCapturedAt(snapshot.summary.capturedAt)}
                      </dd>
                    </div>
                    <div>
                      <dt className="uppercase tracking-wider">
                        Failure signal
                      </dt>
                      <dd className="mt-0.5 text-fg">{failureSignal}</dd>
                    </div>
                  </dl>
                </button>
              </aside>
            ) : null}

            <section
              className="flex min-w-0 flex-1 flex-col"
              aria-label="Frozen trace evidence"
            >
              <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b border-border bg-panel px-3 py-2 text-[11px] text-muted-foreground">
                <span className="font-medium text-fg">Original trace</span>
                {timing ? (
                  <>
                    <span>
                      {formatClockNs(timing.startNs)}–
                      {formatClockNs(timing.endNs)}
                    </span>
                    <span>{formatDurationNs(timing.durationNs)}</span>
                  </>
                ) : (
                  <span>No frozen spans</span>
                )}
                {!layout.dockInspector && selectedDetail ? (
                  <Button
                    size="sm"
                    variant="ghost"
                    className="ml-auto"
                    onClick={() => setInspectorOpen(true)}
                  >
                    <PanelRightOpen size={14} aria-hidden />
                    Inspect span
                  </Button>
                ) : null}
              </div>
              <div className="min-h-0 flex-1">
                <Waterfall
                  spans={spans}
                  selectedSpanId={selectedSpanId}
                  onSelectSpan={selectSpan}
                  hasSelectedTrace
                  mode="recorded"
                />
              </div>
            </section>

            {layout.dockInspector ? (
              <aside
                className="w-[min(25rem,42%)] shrink-0 border-l border-border bg-panel"
                aria-label="Evidence inspector"
              >
                <SpanDetail
                  detail={selectedDetail}
                  loading={false}
                  onClose={() => setSelectedSpanId(null)}
                  evidenceMode="recorded"
                  payloadLoader={loadPayload}
                  onEvidenceError={onEvidenceError}
                />
              </aside>
            ) : null}
          </div>

          {!layout.dockInspector ? (
            <InspectorDrawer
              open={inspectorOpen}
              detail={selectedDetail}
              loading={false}
              onClose={() => setInspectorOpen(false)}
              evidenceMode="recorded"
              payloadLoader={loadPayload}
              onEvidenceError={onEvidenceError}
            />
          ) : null}
        </div>
      )}
      <InvestigationDrawer
        open={investigationDrawerOpen}
        detail={detail}
        onOpenChange={setInvestigationDrawerOpen}
        onBeforeClose={onBeforeLeave}
        onDetailChange={onDetailChange}
        onReload={onReload}
        registerBeforeLeave={registerBeforeLeave}
      />
    </div>
  );
}
