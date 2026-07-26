import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Check,
  CircleHelp,
  GitCompareArrows,
  Pencil,
  Plus,
  Save,
  Trash2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type {
  BranchComparison,
  BranchComparisonChange,
  BranchComparisonStep,
  BranchComparisonTarget,
  BranchDiagnosticAssessmentValue,
  BranchFinding,
  BranchFindingEvidence,
  BranchWorkspaceNode,
  ControlledBranch,
  FailureId,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  failureId: FailureId;
  branch: ControlledBranch;
  workspace: BranchWorkspaceNode;
  target: BranchComparisonTarget;
  originalDisabled: boolean;
  onTargetChange: (target: BranchComparisonTarget) => void;
  onChanged: () => Promise<void>;
  fixture?: BranchComparison;
};

const assessmentOptions: {
  value: BranchDiagnosticAssessmentValue;
  label: string;
}[] = [
  { value: "not_evaluated", label: "Not evaluated" },
  { value: "failed", label: "Failed" },
  { value: "inconclusive", label: "Inconclusive" },
  { value: "diagnostic_pass", label: "Diagnostic pass" },
];

function isSupportedComparison(value: unknown): value is BranchComparison {
  if (!value || typeof value !== "object") return false;
  const comparison = value as Partial<BranchComparison>;
  if (
    comparison.schema !== "debrix.branch-comparison.v1" ||
    comparison.schemaVersion !== 1 ||
    !["pending", "unavailable", "ready"].includes(
      comparison.availability ?? "",
    ) ||
    !["parent", "original"].includes(comparison.target ?? "") ||
    !comparison.intervention ||
    !Array.isArray(comparison.interventions) ||
    !Array.isArray(comparison.path)
  ) {
    return false;
  }
  return comparison.path.every((row) =>
    ["unchanged", "changed", "added", "removed"].includes(row.change),
  );
}

function shortId(value: string): string {
  return value.length > 24
    ? `${value.slice(0, 12)}…${value.slice(-6)}`
    : value;
}

function changeTone(
  change: BranchComparisonChange,
): "neutral" | "recorded" | "edited" | "warning" {
  if (change === "unchanged") return "neutral";
  if (change === "added") return "edited";
  if (change === "removed") return "warning";
  return "recorded";
}

function assessmentTone(
  value: BranchDiagnosticAssessmentValue,
): "neutral" | "failed" | "warning" | "recorded" {
  if (value === "failed") return "failed";
  if (value === "inconclusive") return "warning";
  if (value === "diagnostic_pass") return "recorded";
  return "neutral";
}

function assessmentLabel(value: BranchDiagnosticAssessmentValue): string {
  return (
    assessmentOptions.find((option) => option.value === value)?.label ??
    "Not evaluated"
  );
}

function stepTitle(step: BranchComparisonStep | null): string {
  if (!step) return "No operation";
  const server = step.server ? `${step.server}/` : "";
  return `${step.debrixKind ?? "span"} · ${server}${step.name}`;
}

function StepEvidence({
  label,
  step,
}: {
  label: string;
  step: BranchComparisonStep | null;
}) {
  return (
    <div className="min-w-0">
      <p className="text-[9px] font-semibold uppercase tracking-wider text-muted-foreground">
        {label}
      </p>
      {step ? (
        <>
          <p className="mt-1 truncate font-mono text-[10px] text-fg" title={stepTitle(step)}>
            {stepTitle(step)}
          </p>
          <div className="mt-1 flex flex-wrap gap-1">
            {step.provenance ? (
              <Badge
                tone={step.provenance === "edited" ? "edited" : "recorded"}
                className="px-1.5 text-[9px]"
              >
                {step.provenance}
              </Badge>
            ) : null}
            {step.statusCode === 2 ? (
              <Badge tone="failed" className="px-1.5 text-[9px]">
                Error
              </Badge>
            ) : null}
            {step.agentPath.length ? (
              <span className="truncate text-[9px] text-muted-foreground">
                {step.agentPath.join(" › ")}
              </span>
            ) : null}
          </div>
          {step.output ? (
            <pre className="mt-1.5 max-h-28 overflow-auto whitespace-pre-wrap break-words rounded border border-border bg-bg p-2 font-mono text-[10px] leading-4 text-fg">
              {step.output.preview}
            </pre>
          ) : null}
        </>
      ) : (
        <p className="mt-1 text-[10px] text-muted-foreground">—</p>
      )}
    </div>
  );
}

function currentEvidence(
  comparison: BranchComparison,
  workspace: BranchWorkspaceNode,
): BranchFindingEvidence | null {
  if (
    comparison.availability !== "ready" ||
    !comparison.baseline ||
    !comparison.result ||
    !comparison.canonicalDigest
  ) {
    return null;
  }
  const row = comparison.firstDivergence
    ? comparison.path[comparison.firstDivergence.rowIndex]
    : null;
  return {
    schemaVersion: 1,
    baselineSnapshotId: comparison.baseline.id,
    resultSnapshotId: comparison.result.id,
    comparisonDigest: comparison.canonicalDigest,
    assessmentId: workspace.assessments[0]?.id ?? null,
    boundaryRuleId: comparison.intervention.boundaryRuleId,
    baselineSpanId: row?.baseline?.spanId ?? null,
    resultSpanId: row?.result?.spanId ?? null,
  };
}

export function BranchComparisonPanel({
  failureId,
  branch,
  workspace,
  target,
  originalDisabled,
  onTargetChange,
  onChanged,
  fixture,
}: Props) {
  const [comparison, setComparison] = useState<BranchComparison | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [assessmentValue, setAssessmentValue] =
    useState<BranchDiagnosticAssessmentValue>("not_evaluated");
  const [assessmentSource, setAssessmentSource] = useState<
    "human" | "external_validator"
  >("human");
  const [assessmentNote, setAssessmentNote] = useState("");
  const [validatorName, setValidatorName] = useState("");
  const [validatorRecordId, setValidatorRecordId] = useState("");
  const [validatorReference, setValidatorReference] = useState("");
  const [findingBody, setFindingBody] = useState("");
  const [editingFindingId, setEditingFindingId] = useState<string | null>(null);
  const [editingBody, setEditingBody] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const latest = workspace.attempts[0]?.attempt ?? null;
  const refreshKey = `${latest?.id ?? ""}:${latest?.updatedAt ?? ""}:${workspace.assessments.length}:${workspace.findings.map((finding) => `${finding.id}:${finding.version}`).join(",")}`;

  const loadComparison = useCallback(async () => {
    if (fixture) {
      const value = { ...fixture, target };
      if (!isSupportedComparison(value)) {
        setComparison(null);
        setError("This comparison schema is not supported by this Desktop version.");
        return;
      }
      setComparison(value);
      setError(null);
      return;
    }
    setLoading(true);
    try {
      const value = await invoke<unknown>("get_branch_comparison", {
        input: { failureId, branchId: branch.id, target },
      });
      if (!isSupportedComparison(value)) {
        throw new Error(
          "This comparison schema is not supported by this Desktop version.",
        );
      }
      setComparison(value);
      setError(null);
    } catch (value) {
      if (value instanceof Error) {
        setError(value.message);
        return;
      }
      const structured = coerceFailureServiceError(value);
      const presented = structured
        ? presentFailureError(structured)
        : presentUnknownFailureError();
      setError(`${presented.title} ${presented.message}`);
    } finally {
      setLoading(false);
    }
  }, [branch.id, failureId, fixture, target]);

  useEffect(() => {
    void loadComparison();
  }, [loadComparison, refreshKey]);

  const evidence = useMemo(
    () => (comparison ? currentEvidence(comparison, workspace) : null),
    [comparison, workspace],
  );

  const recordAssessment = async () => {
    if (
      !comparison?.canonicalDigest ||
      !comparison.result ||
      !latest ||
      latest.status !== "completed"
    ) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await invoke("record_branch_assessment", {
        input: {
          branchId: branch.id,
          value: assessmentValue,
          source: assessmentSource,
          label:
            assessmentNote.trim() ||
            assessmentLabel(assessmentValue),
          evidence: {
            schemaVersion: 1,
            attemptId: latest.id,
            resultSnapshotId: comparison.result.id,
            comparisonDigest: comparison.canonicalDigest,
            externalValidator:
              assessmentSource === "external_validator"
                ? {
                    name: validatorName,
                    recordId: validatorRecordId,
                    reference: validatorReference.trim() || null,
                    metadata: {},
                  }
                : null,
          },
        },
      });
      setAssessmentNote("");
      setValidatorName("");
      setValidatorRecordId("");
      setValidatorReference("");
      await onChanged();
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      const presented = structured
        ? presentFailureError(structured)
        : presentUnknownFailureError();
      setError(`${presented.title} ${presented.message}`);
    } finally {
      setBusy(false);
    }
  };

  const createFinding = async () => {
    if (!evidence || !findingBody.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("create_branch_finding", {
        input: {
          branchId: branch.id,
          body: findingBody,
          evidence,
        },
      });
      setFindingBody("");
      await onChanged();
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      const presented = structured
        ? presentFailureError(structured)
        : presentUnknownFailureError();
      setError(`${presented.title} ${presented.message}`);
    } finally {
      setBusy(false);
    }
  };

  const updateFinding = async (finding: BranchFinding) => {
    if (!evidence || !editingBody.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("update_branch_finding", {
        input: {
          branchId: branch.id,
          findingId: finding.id,
          expectedVersion: finding.version,
          body: editingBody,
          evidence,
        },
      });
      setEditingFindingId(null);
      setEditingBody("");
      await onChanged();
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      if (structured?.code === "VERSION_CONFLICT") {
        setEditingFindingId(null);
        setEditingBody("");
        await onChanged();
        setError(
          "This finding changed while you were editing. The latest version has been loaded.",
        );
        return;
      }
      const presented = structured
        ? presentFailureError(structured)
        : presentUnknownFailureError();
      setError(`${presented.title} ${presented.message}`);
    } finally {
      setBusy(false);
    }
  };

  const deleteFinding = async (finding: BranchFinding) => {
    setBusy(true);
    setError(null);
    try {
      await invoke("delete_branch_finding", {
        input: {
          branchId: branch.id,
          findingId: finding.id,
          expectedVersion: finding.version,
        },
      });
      setConfirmDeleteId(null);
      await onChanged();
    } catch (value) {
      const structured = coerceFailureServiceError(value);
      if (structured?.code === "VERSION_CONFLICT") {
        setConfirmDeleteId(null);
        await onChanged();
        setError(
          "This finding changed before deletion. The latest version has been loaded.",
        );
        return;
      }
      const presented = structured
        ? presentFailureError(structured)
        : presentUnknownFailureError();
      setError(`${presented.title} ${presented.message}`);
    } finally {
      setBusy(false);
    }
  };

  const latestAssessment = workspace.assessments[0] ?? null;
  const errorDisappeared =
    comparison?.availability === "ready" &&
    comparison.baselineHasError === true &&
    comparison.resultHasError === false;
  const assessmentReady =
    Boolean(evidence) &&
    (assessmentSource === "human" ||
      (Boolean(validatorName.trim()) && Boolean(validatorRecordId.trim())));

  return (
    <div className="space-y-5">
      <section aria-labelledby="structural-comparison-heading">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3
            id="structural-comparison-heading"
            className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground"
          >
            Structural comparison
          </h3>
          <div
            className="flex rounded-md border border-border bg-control p-0.5"
            role="tablist"
            aria-label="Comparison baseline"
          >
            {(["parent", "original"] as const).map((value) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={target === value}
                disabled={value === "original" && originalDisabled}
                onClick={() => onTargetChange(value)}
                className={`cursor-pointer rounded px-2 py-1 text-[10px] font-medium focus-visible:outline-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-45 ${
                  target === value
                    ? "bg-surface-active text-fg"
                    : "text-muted-foreground hover:text-fg"
                }`}
              >
                {value === "parent" ? "Parent" : "Original"}
              </button>
            ))}
          </div>
        </div>

        {error ? (
          <StatusBanner tone="failure" className="mt-2">
            {error}
          </StatusBanner>
        ) : null}

        {loading || !comparison ? (
          <div className="mt-2 rounded border border-border bg-inset p-4 text-xs text-muted-foreground">
            Computing the immutable comparison…
          </div>
        ) : comparison.availability !== "ready" ? (
          <div className="mt-2 rounded border border-border bg-inset p-4">
            <div className="flex items-center gap-2">
              {comparison.availability === "pending" ? (
                <CircleHelp size={14} className="text-muted-foreground" aria-hidden />
              ) : (
                <AlertTriangle size={14} className="text-warning-fg" aria-hidden />
              )}
              <p className="text-xs font-medium text-fg">
                {comparison.availability === "pending"
                  ? "Comparison pending"
                  : "Comparison unavailable"}
              </p>
            </div>
            <p className="mt-1 text-[11px] text-muted-foreground">
              {comparison.unavailableReason}
            </p>
          </div>
        ) : (
          <div className="mt-2 space-y-2">
            <div className="grid gap-2 sm:grid-cols-3">
              <div className="rounded border border-border bg-inset p-3">
                <p className="text-[9px] uppercase tracking-wider text-muted-foreground">
                  Baseline
                </p>
                <p className="mt-1 font-mono text-[10px] text-fg" title={comparison.baseline?.id}>
                  {comparison.baseline ? shortId(comparison.baseline.id) : "—"}
                </p>
              </div>
              <div className="rounded border border-border bg-inset p-3">
                <p className="text-[9px] uppercase tracking-wider text-muted-foreground">
                  Result
                </p>
                <p className="mt-1 font-mono text-[10px] text-fg" title={comparison.result?.id}>
                  {comparison.result ? shortId(comparison.result.id) : "—"}
                </p>
              </div>
              <div className="rounded border border-border bg-inset p-3">
                <p className="text-[9px] uppercase tracking-wider text-muted-foreground">
                  Path
                </p>
                <p className="mt-1 text-[10px] text-fg">
                  {comparison.path.length} aligned steps
                </p>
              </div>
            </div>

            <div className="rounded border border-border bg-inset p-3">
              <div className="flex flex-wrap items-center gap-2">
                <GitCompareArrows size={14} className="text-primary" aria-hidden />
                <p className="text-xs font-medium text-fg">
                  {comparison.interventionMode === "compound"
                    ? "Ordered interventions"
                    : "Controlled intervention"}
                </p>
                <Badge
                  tone={
                    comparison.interventionMode === "compound"
                      ? "warning"
                      : "edited"
                  }
                >
                  {comparison.interventionMode === "compound"
                    ? "Compound"
                    : "Controlled"}{" "}
                  · {comparison.interventionCount}{" "}
                  {comparison.interventionCount === 1
                    ? "intervention"
                    : "interventions"}
                </Badge>
                {comparison.skippedBoundaryCount ? (
                  <Badge tone="neutral">
                    {comparison.skippedBoundaryCount} skipped
                  </Badge>
                ) : null}
              </div>
              {comparison.interventionMode === "compound" ? (
                <p className="mt-2 text-[11px] text-warning-fg">
                  This comparison describes the combined result. It does not
                  attribute causality to one variable.
                </p>
              ) : null}
              <ol className="mt-2 space-y-1.5">
                {comparison.interventions.map((intervention, index) => (
                  <li
                    key={intervention.boundaryRuleId}
                    className="flex flex-wrap items-center gap-2 rounded border border-border bg-bg px-2.5 py-2 text-[11px] text-muted-foreground"
                  >
                    <span className="font-mono text-fg">{index + 1}</span>
                    <span>
                      {intervention.operationKind} ·{" "}
                      <span className="font-mono text-fg">
                        {intervention.operationName}
                      </span>{" "}
                      · {intervention.boundaryKind.replace(/_/g, " ")} ·
                      sequence {intervention.sequenceIndex}
                    </span>
                    <Badge
                      tone={
                        intervention.provenance === "edited"
                          ? "edited"
                          : intervention.provenance === "recorded"
                            ? "recorded"
                            : "neutral"
                      }
                    >
                      {intervention.provenance ?? "unresolved"}
                    </Badge>
                  </li>
                ))}
              </ol>
              <details className="mt-2 border-t border-border pt-2 text-[10px] text-muted-foreground">
                <summary className="cursor-pointer font-medium text-fg focus-visible:outline-2 focus-visible:outline-ring">
                  Frozen prefix and constants
                </summary>
                {comparison.intervention.frozenRules.length ? (
                  <ol className="mt-2 space-y-1">
                    {comparison.intervention.frozenRules.map((rule) => (
                      <li key={rule.boundaryRuleId} className="font-mono">
                        {rule.sequenceIndex} · {rule.operationKind} ·{" "}
                        {rule.operationName} · {rule.boundaryKind}
                      </li>
                    ))}
                  </ol>
                ) : (
                  <p className="mt-2">No recorded prefix precedes this boundary.</p>
                )}
                <pre className="mt-2 max-h-28 overflow-auto whitespace-pre-wrap break-words rounded border border-border bg-bg p-2 font-mono leading-4 text-fg">
                  {JSON.stringify(comparison.intervention.constants, null, 2)}
                </pre>
              </details>
            </div>

            {comparison.firstDivergence ? (
              <div className="rounded border border-warning-border bg-warning-bg p-3">
                <div className="flex flex-wrap items-center gap-2">
                  <Badge tone="warning">First divergence</Badge>
                  {comparison.firstDivergence.plannedIntervention ? (
                    <Badge tone="edited">
                      At a planned intervention boundary
                    </Badge>
                  ) : (
                    <Badge tone="neutral">
                      Outside planned intervention boundaries
                    </Badge>
                  )}
                </div>
                <p className="mt-1 text-[11px] text-warning-fg">
                  {comparison.firstDivergence.reason}
                </p>
              </div>
            ) : (
              <div className="rounded border border-border bg-inset p-3 text-[11px] text-muted-foreground">
                No structural or observed-output divergence was found.
              </div>
            )}

            <ol
              className="max-h-[30rem] space-y-1.5 overflow-auto"
              aria-label="Aligned branch execution path"
            >
              {comparison.path.map((row, index) => (
                <li
                  key={`${row.baseline?.semanticKey ?? "added"}:${row.result?.semanticKey ?? "removed"}:${index}`}
                  className={`rounded border p-2.5 ${
                    comparison.firstDivergence?.rowIndex === index
                      ? "border-warning-border bg-warning-bg/45"
                      : "border-border bg-bg"
                  }`}
                >
                  <div className="mb-2 flex items-center justify-between gap-2">
                    <Badge tone={changeTone(row.change)}>{row.change}</Badge>
                    <span className="font-mono text-[9px] text-muted-foreground">
                      step {index + 1}
                    </span>
                  </div>
                  <div className="grid gap-2 sm:grid-cols-2">
                    <StepEvidence label="Baseline" step={row.baseline} />
                    <StepEvidence label="Result" step={row.result} />
                  </div>
                </li>
              ))}
            </ol>
          </div>
        )}
      </section>

      <section aria-labelledby="diagnostic-outcome-heading">
        <h3
          id="diagnostic-outcome-heading"
          className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground"
        >
          Diagnostic outcome
        </h3>
        <div className="mt-2 rounded border border-border bg-inset p-3">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <div className="flex items-center gap-2">
                <Badge
                  tone={
                    latestAssessment
                      ? assessmentTone(latestAssessment.value)
                      : "neutral"
                  }
                >
                  {latestAssessment
                    ? assessmentLabel(latestAssessment.value)
                    : "Not evaluated"}
                </Badge>
                {latestAssessment ? (
                  <span className="text-[10px] text-muted-foreground">
                    {latestAssessment.source === "human"
                      ? "Human assessment"
                      : "External validator record"}
                  </span>
                ) : null}
              </div>
              <p className="mt-1 text-[11px] text-muted-foreground">
                {latestAssessment?.label ??
                  "Completion and changed behavior are diagnostic evidence only."}
              </p>
            </div>
            {comparison?.canonicalDigest ? (
              <span
                className="font-mono text-[9px] text-muted-foreground"
                title={comparison.canonicalDigest}
              >
                cmp:{comparison.canonicalDigest.slice(0, 12)}…
              </span>
            ) : null}
          </div>

          {errorDisappeared ? (
            <StatusBanner tone="warning" className="mt-3">
              The captured error is absent in this result. Treat this as
              diagnostic evidence and keep the Failure under investigation.
            </StatusBanner>
          ) : null}

          <div className="mt-3 grid gap-2 sm:grid-cols-2">
            <label className="text-[10px] font-medium text-muted-foreground">
              Assessment
              <select
                value={assessmentValue}
                disabled={!evidence || busy}
                onChange={(event) =>
                  setAssessmentValue(
                    event.target.value as BranchDiagnosticAssessmentValue,
                  )
                }
                className="mt-1 h-8 w-full cursor-pointer rounded border border-border bg-control px-2 text-xs text-fg outline-none focus:border-ring focus:ring-1 focus:ring-ring disabled:cursor-not-allowed"
              >
                {assessmentOptions.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="text-[10px] font-medium text-muted-foreground">
              Source
              <select
                value={assessmentSource}
                disabled={!evidence || busy}
                onChange={(event) =>
                  setAssessmentSource(
                    event.target.value as
                      | "human"
                      | "external_validator",
                  )
                }
                className="mt-1 h-8 w-full cursor-pointer rounded border border-border bg-control px-2 text-xs text-fg outline-none focus:border-ring focus:ring-1 focus:ring-ring disabled:cursor-not-allowed"
              >
                <option value="human">Human</option>
                <option value="external_validator">
                  External validator record
                </option>
              </select>
            </label>
            <label className="text-[10px] font-medium text-muted-foreground">
              Evidence note
              <input
                value={assessmentNote}
                disabled={!evidence || busy}
                maxLength={200}
                onChange={(event) => setAssessmentNote(event.target.value)}
                placeholder="What did you observe?"
                className="mt-1 h-8 w-full rounded border border-border bg-control px-2 text-xs text-fg outline-none placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring"
              />
            </label>
            <Button
              size="sm"
              variant="primary"
              className="self-end justify-self-end px-4 shadow-low"
              disabled={!assessmentReady || busy}
              onClick={() => void recordAssessment()}
            >
              <Check size={13} aria-hidden />
              {busy ? "Recording…" : "Record assessment"}
            </Button>
          </div>
          {assessmentSource === "external_validator" ? (
            <div className="mt-2 grid gap-2 sm:grid-cols-3">
              <label className="text-[10px] font-medium text-muted-foreground">
                Validator name
                <input
                  value={validatorName}
                  required
                  maxLength={200}
                  disabled={!evidence || busy}
                  onChange={(event) => setValidatorName(event.target.value)}
                  placeholder="CI, benchmark, reviewer…"
                  className="mt-1 h-8 w-full rounded border border-border bg-control px-2 text-xs text-fg outline-none placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring"
                />
              </label>
              <label className="text-[10px] font-medium text-muted-foreground">
                External record ID
                <input
                  value={validatorRecordId}
                  required
                  maxLength={500}
                  disabled={!evidence || busy}
                  onChange={(event) => setValidatorRecordId(event.target.value)}
                  placeholder="run-1234"
                  className="mt-1 h-8 w-full rounded border border-border bg-control px-2 font-mono text-xs text-fg outline-none placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring"
                />
              </label>
              <label className="text-[10px] font-medium text-muted-foreground">
                Reference (optional)
                <input
                  value={validatorReference}
                  maxLength={2_000}
                  disabled={!evidence || busy}
                  onChange={(event) => setValidatorReference(event.target.value)}
                  placeholder="URL or artifact reference"
                  className="mt-1 h-8 w-full rounded border border-border bg-control px-2 text-xs text-fg outline-none placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring"
                />
              </label>
              <p className="text-[9px] leading-4 text-muted-foreground sm:col-span-3">
                Debrix stores this supplied record as evidence. It does not run
                the validator.
              </p>
            </div>
          ) : null}

          {workspace.assessments.length ? (
            <details className="mt-3 text-[10px] text-muted-foreground">
              <summary className="cursor-pointer font-medium text-fg focus-visible:outline-2 focus-visible:outline-ring">
                Assessment history ({workspace.assessments.length})
              </summary>
              <ol className="mt-2 space-y-1.5">
                {workspace.assessments.map((assessment) => (
                  <li
                    key={assessment.id}
                    className="flex flex-wrap items-center gap-2 border-l border-border pl-2"
                  >
                    <Badge tone={assessmentTone(assessment.value)}>
                      {assessmentLabel(assessment.value)}
                    </Badge>
                    <span className="text-fg">{assessment.label}</span>
                    <span>{assessment.actor.label}</span>
                  </li>
                ))}
              </ol>
            </details>
          ) : null}
        </div>
      </section>

      <section aria-labelledby="branch-findings-heading">
        <div className="flex items-center justify-between gap-2">
          <h3
            id="branch-findings-heading"
            className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground"
          >
            Evidence-linked findings
          </h3>
          <span className="font-mono text-[9px] text-muted-foreground">
            {workspace.findings.length}
          </span>
        </div>
        <div className="mt-2 rounded border border-border bg-inset p-3">
          <label className="text-[10px] font-medium text-muted-foreground">
            New finding
            <textarea
              value={findingBody}
              disabled={!evidence || busy}
              maxLength={50_000}
              rows={3}
              onChange={(event) => setFindingBody(event.target.value)}
              placeholder="Describe what this comparison supports…"
              className="mt-1 w-full resize-y rounded border border-border bg-control px-2 py-1.5 text-xs leading-5 text-fg outline-none placeholder:text-muted-foreground focus:border-ring focus:ring-1 focus:ring-ring"
            />
          </label>
          <div className="mt-2 flex items-center justify-between gap-2">
            <p className="text-[9px] text-muted-foreground">
              Links the current snapshots, comparison digest, intervention,
              assessment, and first divergence.
            </p>
            <Button
              size="sm"
              disabled={!evidence || !findingBody.trim() || busy}
              onClick={() => void createFinding()}
            >
              <Plus size={13} aria-hidden />
              Add finding
            </Button>
          </div>
        </div>

        {workspace.findings.length ? (
          <ul className="mt-2 space-y-2">
            {workspace.findings.map((finding) => (
              <li
                key={finding.id}
                className="rounded border border-border bg-bg p-3"
              >
                {editingFindingId === finding.id ? (
                  <>
                    <label className="sr-only" htmlFor={`finding-${finding.id}`}>
                      Edit finding
                    </label>
                    <textarea
                      id={`finding-${finding.id}`}
                      autoFocus
                      value={editingBody}
                      rows={3}
                      maxLength={50_000}
                      onChange={(event) => setEditingBody(event.target.value)}
                      className="w-full resize-y rounded border border-border bg-control px-2 py-1.5 text-xs leading-5 text-fg outline-none focus:border-ring focus:ring-1 focus:ring-ring"
                    />
                    <div className="mt-2 flex justify-end gap-1">
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => {
                          setEditingFindingId(null);
                          setEditingBody("");
                        }}
                      >
                        <X size={13} aria-hidden />
                        Cancel
                      </Button>
                      <Button
                        size="sm"
                        disabled={!editingBody.trim() || busy || !evidence}
                        onClick={() => void updateFinding(finding)}
                      >
                        <Save size={13} aria-hidden />
                        Save
                      </Button>
                    </div>
                  </>
                ) : (
                  <>
                    <p className="whitespace-pre-wrap text-xs leading-5 text-fg">
                      {finding.body}
                    </p>
                    <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2">
                      <p className="font-mono text-[9px] text-muted-foreground">
                        v{finding.version} · cmp:
                        {finding.evidence.comparisonDigest.slice(0, 10)}… ·{" "}
                        {finding.actor.label}
                      </p>
                      <div className="flex items-center gap-1">
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={busy || !evidence}
                          onClick={() => {
                            setEditingFindingId(finding.id);
                            setEditingBody(finding.body);
                            setConfirmDeleteId(null);
                          }}
                        >
                          <Pencil size={12} aria-hidden />
                          Edit
                        </Button>
                        {confirmDeleteId === finding.id ? (
                          <>
                            <Button
                              size="sm"
                              variant="ghost"
                              autoFocus
                              onClick={() => setConfirmDeleteId(null)}
                            >
                              Keep
                            </Button>
                            <Button
                              size="sm"
                              variant="danger"
                              disabled={busy}
                              onClick={() => void deleteFinding(finding)}
                            >
                              Delete
                            </Button>
                          </>
                        ) : (
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={busy}
                            onClick={() => {
                              setConfirmDeleteId(finding.id);
                              setEditingFindingId(null);
                            }}
                          >
                            <Trash2 size={12} aria-hidden />
                            Delete
                          </Button>
                        )}
                      </div>
                    </div>
                  </>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-2 text-xs text-muted-foreground">
            No findings have been recorded for this branch.
          </p>
        )}
      </section>
    </div>
  );
}
