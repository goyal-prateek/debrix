import {
  AlertTriangle,
  ArrowDown,
  Focus,
  GitBranch,
  ReceiptText,
  Repeat2,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import {
  compatibilityCopy,
  regressionRecurrenceCopy,
  verificationStatusCopy,
} from "../lib/failureVerification";
import type {
  FailureNarrativeBranch,
  FailureNarrativeModel,
} from "../lib/failureNarrative";
import type { VerificationAttempt } from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  model: FailureNarrativeModel;
  loading: boolean;
  verificationError: string | null;
  branchLoading: boolean;
  branchError: string | null;
  onRetryVerification: () => void;
  onRetryBranches: () => void;
  onOpenBranches: () => void;
  onJumpTo: (
    section:
      | "success-heading"
      | "change-heading"
      | "run-heading"
      | "outcome-heading"
      | "proof-heading"
      | "regressions-heading",
  ) => void;
};

function label(value: string): string {
  return value
    .replace(/_/g, " ")
    .replace(/^./, (letter) => letter.toUpperCase());
}

function branchResult(branch: FailureNarrativeBranch): string {
  if (branch.assessment === "diagnostic_pass") return "Diagnostic pass";
  if (branch.assessment) return label(branch.assessment);
  if (branch.attemptStatus) return label(branch.attemptStatus);
  return "Draft";
}

function branchTone(
  branch: FailureNarrativeBranch,
): "neutral" | "recorded" | "warning" | "failed" | "live" {
  if (branch.assessment === "failed" || branch.attemptStatus === "failed") {
    return "failed";
  }
  if (branch.assessment === "diagnostic_pass") return "warning";
  if (branch.attemptStatus === "running_live") return "live";
  if (branch.attemptStatus === "completed") return "recorded";
  if (
    branch.attemptStatus === "armed" ||
    branch.attemptStatus === "replaying" ||
    branch.attemptStatus === "waiting"
  ) {
    return "warning";
  }
  return "neutral";
}

function verificationTone(
  status: VerificationAttempt["status"],
): "neutral" | "warning" | "live" | "failed" | "verified" {
  if (status === "bound") return "live";
  if (status === "armed") return "warning";
  if (status === "failed" || status === "control_failed") return "failed";
  if (status === "passed" || status === "awaiting_result") return "verified";
  return "neutral";
}

function recurrenceTone(
  state: FailureNarrativeModel["regressions"][number]["recurrenceState"],
): "neutral" | "warning" | "live" | "failed" | "verified" {
  if (state === "recurrence_detected") return "failed";
  if (state === "bound") return "live";
  if (state === "passed") return "verified";
  if (
    state === "armed" ||
    state === "awaiting_result" ||
    state === "failed_historical"
  ) {
    return "warning";
  }
  if (state === "control_failed") return "failed";
  return "neutral";
}

function provenanceLabel(
  provenance: FailureNarrativeBranch["provenance"],
): string {
  if (provenance === "recorded") return "Recorded → Live";
  if (provenance === "edited") return "Edited → Live";
  if (provenance === "live") return "Live";
  return "No committed decision";
}

function BranchItems({ branches }: { branches: FailureNarrativeBranch[] }) {
  return (
    <ul className="space-y-2" aria-label="Diagnostic branch lineage">
      {branches.map((branch) => (
        <li key={branch.id}>
          <div className="rounded border border-border bg-bg p-2.5">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div className="min-w-0">
                <p className="truncate text-xs font-semibold text-fg">
                  {branch.title}
                </p>
                <p className="mt-0.5 text-[10px] text-muted-foreground">
                  Diagnostic branch · depth {branch.depth}
                  {branch.parentId ? " · child experiment" : " · from Original"}
                </p>
              </div>
              <Badge tone={branchTone(branch)}>{branchResult(branch)}</Badge>
            </div>
            <p className="mt-2 line-clamp-2 text-[11px] leading-4 text-muted-foreground">
              {branch.hypothesis}
            </p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              <Badge
                tone={
                  branch.provenance === null
                    ? "neutral"
                    : branch.provenance === "edited"
                      ? "edited"
                      : branch.provenance === "live"
                        ? "live"
                        : "recorded"
                }
              >
                {provenanceLabel(branch.provenance)}
              </Badge>
              <Badge tone="warning">Diagnostic only</Badge>
              {branch.orphaned ? (
                <Badge tone="failed">Parent unavailable</Badge>
              ) : null}
              {branch.cyclic ? (
                <Badge tone="failed">Lineage corrupt</Badge>
              ) : null}
            </div>
          </div>
          {branch.children.length ? (
            <div className="ml-3 border-l border-border-strong pl-3 pt-2">
              <BranchItems branches={branch.children} />
            </div>
          ) : null}
        </li>
      ))}
    </ul>
  );
}

function NarrativeNode({
  icon,
  eyebrow,
  title,
  badge,
  children,
  action,
}: {
  icon: React.ReactNode;
  eyebrow: string;
  title: string;
  badge?: React.ReactNode;
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <li className="relative pl-8">
      <span
        className="absolute left-0 top-0.5 flex size-6 items-center justify-center rounded-full border border-border-strong bg-panel text-muted-foreground"
        aria-hidden
      >
        {icon}
      </span>
      <article className="rounded-md border border-border bg-panel p-3 shadow-low">
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div className="min-w-0">
            <p className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              {eyebrow}
            </p>
            <h4 className="mt-0.5 text-xs font-semibold text-fg">{title}</h4>
          </div>
          {badge}
        </div>
        <div className="mt-2 text-[11px] leading-5 text-muted-foreground">
          {children}
        </div>
        {action ? <div className="mt-2">{action}</div> : null}
      </article>
    </li>
  );
}

function NarrativeLoading() {
  return (
    <div
      className="space-y-2"
      aria-busy="true"
      aria-label="Loading verification narrative"
    >
      <div className="h-20 animate-pulse rounded border border-border bg-panel motion-reduce:animate-none" />
      <div className="h-24 animate-pulse rounded border border-border bg-panel motion-reduce:animate-none" />
      <p className="text-xs text-muted-foreground">
        Loading verification evidence…
      </p>
    </div>
  );
}

export function FailureNarrative({
  model,
  loading,
  verificationError,
  branchLoading,
  branchError,
  onRetryVerification,
  onRetryBranches,
  onOpenBranches,
  onJumpTo,
}: Props) {
  const verification = model.verification;
  const proof = model.proof;
  const hasRecurrence = model.regressions.some(
    (regression) => regression.recurrenceState === "recurrence_detected",
  );

  return (
    <section
      className="rounded-lg border border-border bg-bg p-3 sm:p-4"
      aria-labelledby="failure-narrative-heading"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2
            id="failure-narrative-heading"
            className="text-sm font-semibold text-fg"
          >
            Failure narrative
          </h2>
          <p className="mt-1 max-w-3xl text-xs leading-5 text-muted-foreground">
            Diagnosis and proof are separate lanes. A diagnostic branch may
            motivate a project change, but it never becomes that change or its
            verification.
          </p>
        </div>
        <Badge tone={proof.fixedNow ? "verified" : "neutral"}>
          {proof.fixedNow ? "Fixed with proof" : "Proof incomplete"}
        </Badge>
      </div>

      <div className="mt-4 grid items-start gap-4 lg:grid-cols-2">
        <article
          className="rounded-md border border-border bg-panel/40 p-3"
          aria-labelledby="diagnosis-lane-heading"
        >
          <div className="mb-3">
            <p className="text-[10px] font-medium uppercase tracking-wider text-warning-fg">
              Diagnostic lane
            </p>
            <h3
              id="diagnosis-lane-heading"
              className="mt-0.5 text-xs font-semibold text-fg"
            >
              What helped isolate the failure
            </h3>
          </div>
          <ol className="space-y-3 border-l border-border-strong pl-3">
            <NarrativeNode
              icon={<Focus size={13} />}
              eyebrow="Original"
              title="Immutable Failure evidence"
              badge={<Badge tone="recorded">Recorded</Badge>}
            >
              <p>
                Snapshot{" "}
                <span className="font-mono text-fg">
                  {model.original.snapshotId}
                </span>
                {" · "}
                {label(model.original.completeness)} evidence
              </p>
              <p
                className="truncate font-mono text-[10px] text-fg"
                title={model.original.sourceTraceId}
              >
                Source {model.original.sourceTraceId}
              </p>
            </NarrativeNode>
            <NarrativeNode
              icon={<GitBranch size={13} />}
              eyebrow="Diagnosis"
              title={`${model.branchCount} controlled ${
                model.branchCount === 1 ? "branch" : "branches"
              }`}
              badge={<Badge tone="warning">Diagnostic only</Badge>}
              action={
                <Button size="sm" variant="ghost" onClick={onOpenBranches}>
                  Open branch workspace
                </Button>
              }
            >
              {branchLoading ? (
                <p role="status">Loading diagnostic lineage…</p>
              ) : branchError ? (
                <div role="alert">
                  <p className="text-danger-fg">{branchError}</p>
                  <Button
                    className="mt-2"
                    size="sm"
                    variant="secondary"
                    onClick={onRetryBranches}
                  >
                    Retry branch lineage
                  </Button>
                </div>
              ) : model.branches.length ? (
                <BranchItems branches={model.branches} />
              ) : (
                <p>
                  No diagnostic branches yet. Original evidence remains the
                  investigation root.
                </p>
              )}
            </NarrativeNode>
          </ol>
        </article>

        <article
          className="rounded-md border border-border bg-panel/40 p-3"
          aria-labelledby="proof-lane-heading"
        >
          <div className="mb-3">
            <p className="text-[10px] font-medium uppercase tracking-wider text-verify">
              Production proof lane
            </p>
            <h3
              id="proof-lane-heading"
              className="mt-0.5 text-xs font-semibold text-fg"
            >
              What actually changed and proved success
            </h3>
          </div>
          <div className="mb-3 flex items-start gap-2 rounded border border-warning-border bg-warning-bg p-2.5 text-[11px] leading-4 text-warning-fg">
            <ArrowDown size={13} className="mt-0.5 shrink-0" aria-hidden />
            <p>
              Diagnostic boundary: the project-owned change below is recorded
              independently. It is never promoted from an edited branch.
            </p>
          </div>

          {loading ? (
            <NarrativeLoading />
          ) : verificationError ? (
            <StatusBanner tone="failure">
              <div>
                <p className="font-medium">
                  Verification evidence is unavailable
                </p>
                <p className="mt-1 text-xs">{verificationError}</p>
                <Button
                  className="mt-2"
                  size="sm"
                  variant="secondary"
                  onClick={onRetryVerification}
                >
                  Retry verification data
                </Button>
              </div>
            </StatusBanner>
          ) : (
            <ol className="space-y-3 border-l border-border-strong pl-3">
              <NarrativeNode
                icon={<Wrench size={13} />}
                eyebrow="Actual change"
                title={
                  model.actualChange
                    ? model.actualChange.summary
                    : "No actual change recorded"
                }
                badge={
                  model.actualChange ? (
                    <Badge tone="neutral">
                      {label(model.actualChange.changeType)} · r
                      {model.actualChange.revision}
                    </Badge>
                  ) : (
                    <Badge tone="warning">Required</Badge>
                  )
                }
                action={
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => onJumpTo("change-heading")}
                  >
                    {model.actualChange
                      ? "Review actual change"
                      : "Record change"}
                  </Button>
                }
              >
                {model.actualChange ? (
                  <>
                    <p>Project-owned reference</p>
                    <p
                      className="truncate font-mono text-[10px] text-fg"
                      title={model.actualChange.reference}
                    >
                      {model.actualChange.reference}
                    </p>
                  </>
                ) : (
                  <p>
                    Record the production source, prompt, schema, model, tool,
                    or policy revision that will be verified.
                  </p>
                )}
              </NarrativeNode>

              <NarrativeNode
                icon={<ShieldCheck size={13} />}
                eyebrow="No-override verification"
                title={
                  verification
                    ? `${label(verification.purpose)} · ${label(
                        verification.status,
                      )}`
                    : "No verification attempt"
                }
                badge={
                  verification ? (
                    <Badge tone={verificationTone(verification.status)}>
                      {verification.auditState === "passed"
                        ? "No-override audit passed"
                        : label(verification.auditState)}
                    </Badge>
                  ) : (
                    <Badge tone="neutral">Not started</Badge>
                  )
                }
                action={
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() =>
                      onJumpTo(
                        verification?.status === "awaiting_result"
                          ? "outcome-heading"
                          : "run-heading",
                      )
                    }
                  >
                    {verification ? "Open verification" : "Set up verification"}
                  </Button>
                }
              >
                {verification ? (
                  <dl className="grid gap-x-3 gap-y-1 sm:grid-cols-2">
                    <div>
                      <dt>Purpose</dt>
                      <dd className="text-fg">{label(verification.purpose)}</dd>
                    </div>
                    <div>
                      <dt>Scenario invocation</dt>
                      <dd className="text-fg">
                        {verification.invocationOwner}
                      </dd>
                    </div>
                    <div>
                      <dt>Validator</dt>
                      <dd className="text-fg">
                        {verification.contractType
                          ? label(verification.contractType)
                          : "Unavailable"}
                        {" · "}
                        {verification.validatorOwner}
                      </dd>
                    </div>
                    <div className="sm:col-span-2">
                      <dt>State</dt>
                      <dd className="text-fg">
                        {verificationStatusCopy(verification)}
                      </dd>
                    </div>
                    <div className="sm:col-span-2">
                      <dt>Pins</dt>
                      <dd className="font-mono text-[10px] text-fg">
                        Contract r{verification.contractRevision} · Actual
                        change r{verification.actualChangeRevision}
                      </dd>
                    </div>
                  </dl>
                ) : (
                  <p>
                    The user or coding agent invokes the original scenario.
                    Debrix only returns bindings and audits the bound trace.
                  </p>
                )}
              </NarrativeNode>

              <NarrativeNode
                icon={<ReceiptText size={13} />}
                eyebrow="Proof"
                title={
                  proof.fixedProof
                    ? proof.fixedNow
                      ? "Immutable Fixed receipt"
                      : "Historical Fixed receipt"
                    : proof.outcome
                      ? `${label(proof.outcome)} verification evidence`
                      : "No evaluated proof"
                }
                badge={
                  proof.fixedProof ? (
                    <Badge tone="verified">
                      {proof.fixedNow ? "Fixed" : "Proof retained"}
                    </Badge>
                  ) : proof.outcome === "failed" ? (
                    <Badge tone="failed">Failed</Badge>
                  ) : proof.outcome === "inconclusive" ? (
                    <Badge tone="neutral">Inconclusive</Badge>
                  ) : proof.outcome === "passed" ? (
                    <Badge tone="warning">Passed · not Fixed</Badge>
                  ) : (
                    <Badge tone="neutral">Pending</Badge>
                  )
                }
                action={
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => onJumpTo("proof-heading")}
                  >
                    Open proof
                  </Button>
                }
              >
                {proof.compatibility && proof.compatibility !== "current" ? (
                  <p className="text-warning-fg">
                    {compatibilityCopy(proof.compatibility)}
                  </p>
                ) : proof.fixedProof ? (
                  <p>
                    Passing current-compatible evidence created receipt{" "}
                    <span className="font-mono text-fg">
                      {proof.fixedProof.id}
                    </span>
                    .{" "}
                    {hasRecurrence
                      ? "The failed regression rerun left this historical Fixed proof unchanged. Reopen the investigation explicitly to resume work."
                      : "Reopening preserves it."}
                  </p>
                ) : (
                  <p>
                    Only a current-compatible passing fix verification can
                    create Fixed proof.
                  </p>
                )}
              </NarrativeNode>

              <NarrativeNode
                icon={
                  hasRecurrence ? (
                    <AlertTriangle size={13} />
                  ) : (
                    <Repeat2 size={13} />
                  )
                }
                eyebrow="Regression"
                title={`${model.regressions.length} durable ${
                  model.regressions.length === 1 ? "recipe" : "recipes"
                }`}
                badge={
                  hasRecurrence ? (
                    <Badge tone="failed">Recurrence detected</Badge>
                  ) : (
                    <Badge tone="neutral">
                      {model.regressions.length ? "History retained" : "None"}
                    </Badge>
                  )
                }
                action={
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => onJumpTo("regressions-heading")}
                  >
                    Open regressions
                  </Button>
                }
              >
                {model.regressions.length ? (
                  <ul className="space-y-2">
                    {model.regressions.map((regression) => (
                      <li
                        key={regression.id}
                        className="rounded border border-border bg-bg p-2"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <span className="font-medium text-fg">
                            {regression.name}
                          </span>
                          <Badge
                            tone={recurrenceTone(regression.recurrenceState)}
                          >
                            {regression.recurrenceState ===
                            "recurrence_detected"
                              ? "Recurrence detected"
                              : label(regression.recurrenceState)}
                          </Badge>
                        </div>
                        <p className="mt-1">
                          Recipe r{regression.recipeRevision} ·{" "}
                          {label(regression.executionOwner)} invocation ·{" "}
                          {label(regression.status)}
                        </p>
                        <p className="mt-0.5">
                          {regressionRecurrenceCopy(regression.recurrenceState)}
                        </p>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p>
                    Regression generation unlocks only after current-compatible
                    Fixed proof.
                  </p>
                )}
              </NarrativeNode>
            </ol>
          )}
        </article>
      </div>
    </section>
  );
}
