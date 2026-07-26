import {
  ExternalLink,
  GitBranch,
  Play,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  ORIGINAL_LINEAGE_ID,
  type LineageId,
} from "../lib/branchLineage";
import {
  boundaryLiveLabel,
  boundaryMoment,
  boundaryProvenanceLabel,
  boundaryRecordedLabel,
  messageSummary,
} from "../lib/branchBoundaryUi";
import type {
  BranchComparison,
  BranchId,
  BranchGraph,
  BranchWorkspaceNode,
  FailureDetail,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { BranchComparisonPanel } from "./BranchComparisonPanel";

type Props = {
  detail: {
    snapshot: Pick<FailureDetail["snapshot"], "summary">;
  };
  graph: BranchGraph;
  selectedId: LineageId;
  workspace: BranchWorkspaceNode | null;
  loading: boolean;
  hasActiveAttempt: boolean;
  onBranchFrom: (
    parentId: LineageId,
    label: string,
    trigger: HTMLButtonElement,
  ) => void;
  onArm: (branchId: BranchId) => Promise<void>;
  guidedExperiments?: boolean;
  onOpenTrace: (traceId: string, startedAtNs: number | null) => void;
  onChanged: () => Promise<void>;
  comparisonFixture?: BranchComparison;
};

function shortId(value: string): string {
  return value.length > 24
    ? `${value.slice(0, 12)}…${value.slice(-6)}`
    : value;
}

function pretty(value: unknown): string {
  return JSON.stringify(value, null, 2);
}

export function BranchInspector({
  detail,
  graph,
  selectedId,
  workspace,
  loading,
  hasActiveAttempt,
  onBranchFrom,
  onArm,
  guidedExperiments = false,
  onOpenTrace,
  onChanged,
  comparisonFixture,
}: Props) {
  const [compareTarget, setCompareTarget] = useState<"parent" | "original">(
    "parent",
  );
  useEffect(() => setCompareTarget("parent"), [selectedId]);

  const graphNode =
    selectedId === ORIGINAL_LINEAGE_ID
      ? null
      : (graph.nodes.find((node) => node.branch.id === selectedId) ?? null);
  const branch = graphNode?.branch ?? null;
  const latest = workspace?.attempts[0] ?? null;
  const selectedRules = branch?.boundaryRules.filter(
    (rule) => rule.role === "selected",
  ) ?? [];
  const selectedRule = selectedRules[0];
  const boundaryKind = selectedRule?.boundaryKind ?? "result";
  const inputBoundary = selectedRule?.boundaryKind === "input";
  const messageBoundary = selectedRule?.boundaryKind === "messages";
  const modelOutputBoundary = selectedRule?.boundaryKind === "model_output";
  const selectedRecord = useMemo(
    () =>
      latest?.occurrences.find(
        (record) =>
          record.occurrence.boundaryRuleId === selectedRule?.id,
      ) ?? null,
    [latest?.occurrences, selectedRule?.id],
  );
  const decision = selectedRecord?.decision ?? null;
  const parentNode = branch?.parentBranchId
    ? graph.nodes.find((node) => node.branch.id === branch.parentBranchId)
    : null;
  const canBranchFrom =
    selectedId === ORIGINAL_LINEAGE_ID ||
    graphNode?.latestAttempt?.status === "completed";
  if (selectedId === ORIGINAL_LINEAGE_ID) {
    return (
      <section
        className="h-full min-h-0 overflow-auto rounded-lg border border-border bg-panel"
        aria-labelledby="branch-detail-heading"
      >
        <div className="border-b border-border px-4 py-3">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <div className="flex items-center gap-2">
                <Badge tone="recorded">Recorded</Badge>
                <span className="font-mono text-[10px] text-muted-foreground">
                  Immutable root
                </span>
              </div>
              <h2
                id="branch-detail-heading"
                tabIndex={-1}
                className="mt-2 rounded-sm text-sm font-semibold text-fg outline-none focus:ring-2 focus:ring-ring"
              >
                Original Failure evidence
              </h2>
              <p className="mt-1 text-xs leading-5 text-muted-foreground">
                Every experiment descends from this frozen snapshot. Creating a
                branch never mutates it.
              </p>
            </div>
            <Button
              onClick={(event) =>
                onBranchFrom(
                  ORIGINAL_LINEAGE_ID,
                  "Original evidence",
                  event.currentTarget,
                )
              }
            >
              <GitBranch size={14} aria-hidden />
              {guidedExperiments ? "Try a change" : "Branch from here"}
            </Button>
          </div>
        </div>
        <div className="space-y-4 p-4">
          <dl className="grid gap-3 text-xs sm:grid-cols-2">
            <div className="rounded-md border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                Snapshot
              </dt>
              <dd className="mt-1 font-mono text-fg" title={graph.originalSnapshotId}>
                {shortId(graph.originalSnapshotId)}
              </dd>
            </div>
            <div className="rounded-md border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                Digest
              </dt>
              <dd
                className="mt-1 font-mono text-fg"
                title={graph.originalSnapshotDigest}
              >
                sha256:{graph.originalSnapshotDigest.slice(0, 16)}…
              </dd>
            </div>
          </dl>
          <div>
            <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
              Captured evidence
            </h3>
            <div className="mt-2 grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
              {[
                ["Spans", detail.snapshot.summary.spanCount],
                ["Attributes", detail.snapshot.summary.attributeCount],
                ["Events", detail.snapshot.summary.eventCount],
                ["Payloads", detail.snapshot.summary.payloadCount],
              ].map(([label, value]) => (
                <div key={label} className="rounded border border-border bg-bg p-2">
                  <p className="text-[10px] text-muted-foreground">{label}</p>
                  <p className="mt-1 font-mono font-medium text-fg">{value}</p>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>
    );
  }

  if (!branch || !graphNode || loading || !workspace) {
    return (
      <section className="h-full rounded-lg border border-border bg-panel p-6 text-center">
        <p className="text-sm font-medium text-fg">
          {loading ? "Loading branch evidence…" : "Branch detail unavailable"}
        </p>
      </section>
    );
  }

  return (
    <section
      className="h-full min-h-0 overflow-auto rounded-lg border border-border bg-panel"
      aria-labelledby="branch-detail-heading"
    >
      <div className="border-b border-border px-4 py-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Badge
                tone={
                  graphNode.latestProvenance === "edited"
                    ? "edited"
                    : graphNode.latestProvenance === "recorded"
                      ? "recorded"
                      : "neutral"
                }
              >
                {graphNode.latestProvenance
                  ? boundaryProvenanceLabel(
                      boundaryKind,
                      graphNode.latestProvenance,
                    )
                  : "No decision"}
              </Badge>
              {branch.parentBranchId ? <Badge tone="edited">Nested</Badge> : null}
              <Badge
                tone={
                  branch.interventionMode === "compound"
                    ? "warning"
                    : "edited"
                }
              >
                {branch.interventionMode === "compound"
                  ? "Compound branch"
                  : "Controlled branch"}{" "}
                · {branch.interventionCount}{" "}
                {branch.interventionCount === 1
                  ? "intervention"
                  : "interventions"}
              </Badge>
              {branch.skippedBoundaryCount ? (
                <Badge tone="neutral">
                  {branch.skippedBoundaryCount} skipped
                </Badge>
              ) : null}
              <span className="font-mono text-[10px] text-muted-foreground">
                depth {branch.depth}
              </span>
            </div>
            <h2
              id="branch-detail-heading"
              tabIndex={-1}
              className="mt-2 rounded-sm text-sm font-semibold text-fg outline-none focus:ring-2 focus:ring-ring"
            >
              {branch.title}
            </h2>
            <p className="mt-1 text-xs leading-5 text-muted-foreground">
              {branch.hypothesis}
            </p>
          </div>
          <div className="flex flex-wrap gap-2">
            {canBranchFrom ? (
              <Button
                variant="secondary"
                onClick={(event) =>
                  onBranchFrom(branch.id, branch.title, event.currentTarget)
                }
              >
                <GitBranch size={14} aria-hidden />
                {guidedExperiments ? "Try another change" : "Branch from here"}
              </Button>
            ) : null}
            {!guidedExperiments && !hasActiveAttempt ? (
              <Button onClick={() => void onArm(branch.id)}>
                <Play size={14} aria-hidden />
                Arm branch
              </Button>
            ) : null}
          </div>
        </div>
      </div>

      <div className="space-y-5 p-4">
        <section>
          <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            Divergence
          </h3>
          <dl className="mt-2 grid gap-2 text-xs sm:grid-cols-2">
            <div className="rounded border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                Parent
              </dt>
              <dd className="mt-1 text-fg">
                {parentNode?.branch.title ?? "Original evidence"}
              </dd>
            </div>
            <div className="rounded border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                {branch.interventionMode === "compound"
                  ? "Changed boundaries"
                  : "Changed boundary"}
              </dt>
              <dd className="mt-1 font-mono text-fg">
                {branch.interventionMode === "compound"
                  ? `${branch.interventionCount} ordered edits; inspect the comparison below for each boundary`
                  : <>
                      {selectedRule?.operationKind} ·{" "}
                      {selectedRule?.operationServer
                        ? `${selectedRule.operationServer}/`
                        : ""}
                      {selectedRule?.operationName}
                      {" · "}
                      {boundaryMoment(boundaryKind)}
                    </>}
              </dd>
            </div>
            <div className="rounded border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                Frozen prefix
              </dt>
              <dd className="mt-1 text-fg">
                {branch.boundaryRules.filter((rule) => rule.role === "frozen").length}{" "}
                recorded operations
              </dd>
            </div>
            <div className="rounded border border-border bg-inset p-3">
              <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
                {branch.interventionMode === "compound"
                  ? "Combined change"
                  : "Changed variable"}
              </dt>
              <dd className="mt-1 text-fg">
                {branch.changeSummary ??
                  (inputBoundary
                    ? "Selected operation arguments"
                    : messageBoundary
                      ? "Selected provider messages"
                      : modelOutputBoundary
                        ? "Selected model output"
                        : "Selected result envelope")}
              </dd>
            </div>
          </dl>
        </section>

        {branch.interventionMode === "compound" ? (
          <StatusBanner tone="warning">
            <p className="font-medium">
              This result reflects {branch.interventionCount} combined edits.
            </p>
            <p className="mt-1 text-xs">
              Compare the combined execution outcome only. Debrix does not
              attribute causality to any single variable in a compound branch.
            </p>
          </StatusBanner>
        ) : null}

        <section>
          <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            Selected boundary values
          </h3>
          <div className="mt-2 grid gap-2 lg:grid-cols-2">
            <div className="min-w-0 rounded border border-border bg-inset p-3">
              <div className="flex items-center gap-2">
                <Badge tone="recorded">Recorded</Badge>
                <span className="text-[10px] text-muted-foreground">
                  {boundaryRecordedLabel(boundaryKind)}
                </span>
                {messageBoundary &&
                messageSummary(selectedRule?.recordedValue) ? (
                  <span className="text-[10px] text-muted-foreground">
                    {messageSummary(selectedRule?.recordedValue)}
                  </span>
                ) : null}
              </div>
              <pre className="mt-2 max-h-52 overflow-auto font-mono text-[11px] leading-5 text-fg">
                {pretty(selectedRule?.recordedValue ?? null)}
              </pre>
            </div>
            <div className="min-w-0 rounded border border-border bg-inset p-3">
              <div className="flex items-center gap-2">
                <Badge
                  tone={
                    decision?.provenance === "edited"
                      ? "edited"
                      : decision?.provenance === "recorded"
                        ? "recorded"
                        : "neutral"
                  }
                >
                  {decision?.provenance
                    ? boundaryProvenanceLabel(
                        boundaryKind,
                        decision.provenance,
                      )
                    : "Unresolved"}
                </Badge>
                {decision ? (
                  <Badge tone="live">
                    {boundaryLiveLabel(boundaryKind)}
                  </Badge>
                ) : null}
              </div>
              <pre className="mt-2 max-h-52 overflow-auto font-mono text-[11px] leading-5 text-fg">
                {decision
                  ? pretty(decision.payload)
                  : messageBoundary
                    ? "No message decision has been recorded."
                    : modelOutputBoundary
                      ? "No model-output decision has been recorded."
                      : inputBoundary
                        ? "No input decision has been recorded."
                        : "No selected-boundary decision has been recorded."}
              </pre>
              {inputBoundary || messageBoundary ? (
                <p className="mt-2 border-t border-border pt-2 text-[10px] text-muted-foreground">
                  {messageBoundary ? "Message descriptor" : "Parameter descriptor"} ·{" "}
                  <span className="font-mono text-fg">
                    {messageBoundary
                      ? "role-locked list"
                      : `${
                          Array.isArray(selectedRule?.descriptor.parameters)
                            ? selectedRule.descriptor.parameters.length
                            : 0
                        } parameters`}{" "}
                    · JSON{" "}
                    {String(selectedRule?.descriptor.jsonKind ?? "object")}
                  </span>
                </p>
              ) : null}
            </div>
          </div>
        </section>

        <section>
          <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            Result evidence
          </h3>
          <div className="mt-2 rounded border border-border bg-inset p-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <p className="text-xs font-medium text-fg">Latest attempt result</p>
                <p className="mt-1 text-[11px] text-muted-foreground">
                  The immutable result snapshot anchors comparison, assessment,
                  and findings.
                </p>
              </div>
              {latest?.attempt.resultTraceId ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() =>
                    onOpenTrace(latest.attempt.resultTraceId!, null)
                  }
                >
                  Open result trace
                  <ExternalLink size={13} aria-hidden />
                </Button>
              ) : null}
            </div>
            {latest?.attempt.resultSnapshotId ? (
              <p className="mt-2 font-mono text-[10px] text-muted-foreground">
                Result snapshot {shortId(latest.attempt.resultSnapshotId)}
              </p>
            ) : null}
          </div>
        </section>

        <BranchComparisonPanel
          failureId={graph.failureId}
          branch={branch}
          workspace={workspace}
          target={compareTarget}
          originalDisabled={
            graphNode.compareToParentSnapshotId ===
            graphNode.compareToOriginalSnapshotId
          }
          onTargetChange={setCompareTarget}
          onChanged={onChanged}
          fixture={comparisonFixture}
        />

        <section>
          <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            Attempt history
          </h3>
          {workspace.attempts.length ? (
            <ol className="mt-2 space-y-2">
              {workspace.attempts.map((record) => (
                <li
                  key={record.attempt.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded border border-border bg-bg px-3 py-2 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge
                      tone={
                        record.attempt.status === "failed"
                          ? "failed"
                          : record.attempt.status === "running_live"
                            ? "live"
                            : "neutral"
                      }
                    >
                      {record.attempt.status.replace("_", " ")}
                    </Badge>
                    <span>Attempt {record.attempt.attemptNumber}</span>
                    <span className="font-mono text-[10px] text-muted-foreground">
                      {record.occurrences.length} boundaries
                    </span>
                  </div>
                  {record.attempt.failureMessage ? (
                    <span className="text-[11px] text-danger-fg">
                      {record.attempt.failureMessage}
                    </span>
                  ) : null}
                </li>
              ))}
            </ol>
          ) : (
            <p className="mt-2 text-xs text-muted-foreground">
              Draft branch. Arm it when the connected agent is ready.
            </p>
          )}
        </section>
      </div>
    </section>
  );
}
