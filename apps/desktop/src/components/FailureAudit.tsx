import { invoke } from "@tauri-apps/api/core";
import { Download, RefreshCw, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type {
  FailureAuditExport,
  FailureAuditFact,
  FailureAuditReport,
  FailureId,
} from "../lib/types";
import { evidenceStatePresentation } from "../lib/failureStatePresentation";
import { FailureStateSummary } from "./FailureStateSummary";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

function title(value: string): string {
  return value
    .toLowerCase()
    .replace(/_/g, " ")
    .replace(/^./, (letter) => letter.toUpperCase());
}

function dateTime(value: string): string {
  const parsed = new Date(value);
  return Number.isNaN(parsed.valueOf()) ? value : parsed.toLocaleString();
}

function shortDigest(value: string): string {
  return `sha256:${value.slice(0, 12)}…${value.slice(-6)}`;
}

export function FailureAuditScopeDisclosure() {
  return (
    <p className="mt-1 max-w-2xl text-xs leading-5 text-muted-foreground">
      A read-only projection of immutable workflow facts. It includes stable
      identifiers, states, digests, actors, and timestamps—not prompts,
      evidence values, payload bodies, paths, URLs, commands, tokens, or
      account identity.
    </p>
  );
}

function FactBadges({ fact }: { fact: FailureAuditFact }) {
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {fact.provenance ? (
        <Badge tone={fact.provenance === "LIVE" ? "live" : "recorded"}>
          {title(fact.provenance)}
        </Badge>
      ) : null}
      {fact.outcome ? (
        <Badge
          tone={
            fact.outcome === "PASSED"
              ? "verified"
              : fact.outcome === "FAILED" ||
                  fact.outcome === "CONTROL_FAILED"
                ? "failed"
                : fact.outcome === "INCONCLUSIVE"
                  ? "warning"
                  : "neutral"
          }
        >
          {title(fact.outcome)}
        </Badge>
      ) : null}
      {fact.decisionKind ? (
        <Badge tone="neutral">{title(fact.decisionKind)}</Badge>
      ) : null}
      {fact.boundaryKind ? (
        <Badge tone="neutral">{title(fact.boundaryKind)} boundary</Badge>
      ) : null}
      {fact.noOverrideVerified === true ? (
        <Badge tone="verified">No-override verified</Badge>
      ) : null}
    </div>
  );
}

function downloadAudit(result: FailureAuditExport): void {
  const blob = new Blob([`${JSON.stringify(result, null, 2)}\n`], {
    type: "application/json",
  });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `debrix-failure-audit-${result.report.subject.failureId}-${result.receipt.id}.json`;
  anchor.click();
  URL.revokeObjectURL(url);
}

export function FailureAudit({ failureId }: { failureId: FailureId }) {
  const [report, setReport] = useState<FailureAuditReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState(false);
  const [announcement, setAnnouncement] = useState("");

  const load = useCallback(async () => {
    setLoading(true);
    setError(false);
    try {
      setReport(
        await invoke<FailureAuditReport>("get_failure_audit_report", {
          failureId,
        }),
      );
    } catch {
      setError(true);
    } finally {
      setLoading(false);
    }
  }, [failureId]);

  useEffect(() => {
    void load();
  }, [load]);

  const exportReport = useCallback(async () => {
    if (exporting) return;
    setExporting(true);
    setError(false);
    try {
      const result = await invoke<FailureAuditExport>(
        "export_failure_audit_report",
        { failureId },
      );
      downloadAudit(result);
      setReport({
        ...result.report,
        priorExports: [...result.report.priorExports, result.receipt],
      });
      setAnnouncement("Audit report exported and its receipt was recorded.");
    } catch {
      setError(true);
      setAnnouncement("Audit export failed safely. No report was downloaded.");
    } finally {
      setExporting(false);
    }
  }, [exporting, failureId]);

  if (loading && !report) {
    return (
      <div
        aria-busy="true"
        aria-label="Loading Failure audit"
        className="mx-auto w-full max-w-5xl space-y-3 p-5"
      >
        <div className="h-32 animate-pulse rounded border border-border bg-panel" />
        <div className="h-48 animate-pulse rounded border border-border bg-panel" />
      </div>
    );
  }

  if (error && !report) {
    return (
      <div className="mx-auto w-full max-w-3xl p-5">
        <StatusBanner tone="failure">
          <p className="font-semibold">The audit report is unavailable.</p>
          <p className="mt-1 text-xs">
            Debrix left the Failure and its evidence unchanged.
          </p>
          <Button className="mt-3" onClick={() => void load()} size="sm">
            <RefreshCw aria-hidden size={14} />
            Retry
          </Button>
        </StatusBanner>
      </div>
    );
  }

  if (!report) return null;

  return (
    <div className="mx-auto w-full max-w-5xl space-y-4 p-4 sm:p-5">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <FailureStateSummary
        headingId="audit-state-heading"
        state={evidenceStatePresentation(report.subject.evidenceCompleteness)}
      />
      <section
        aria-labelledby="failure-audit-heading"
        className="rounded-lg border border-border bg-panel p-4"
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <ShieldCheck aria-hidden className="text-verify" size={18} />
              <h2
                className="text-sm font-semibold text-fg"
                id="failure-audit-heading"
              >
                Forensic audit report
              </h2>
            </div>
            <FailureAuditScopeDisclosure />
          </div>
          <Button
            disabled={exporting}
            onClick={() => void exportReport()}
            variant="primary"
          >
            <Download aria-hidden size={14} />
            {exporting ? "Exporting…" : "Export audit report"}
          </Button>
        </div>
        {error ? (
          <StatusBanner className="mt-3" tone="warning">
            The last export failed safely. The existing audit report remains
            available and no local evidence was changed.
          </StatusBanner>
        ) : null}
        <dl className="mt-4 grid gap-3 text-xs sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <dt className="text-muted-foreground">Schema</dt>
            <dd className="mt-1 font-mono text-fg">{report.schema}</dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Failure version</dt>
            <dd className="mt-1 font-mono text-fg">
              {report.subject.failureVersion}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Evidence</dt>
            <dd className="mt-1 text-fg">
              {title(report.subject.evidenceCompleteness)}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Evidence digest</dt>
            <dd
              className="mt-1 truncate font-mono text-fg"
              title={report.subject.evidenceDigest}
            >
              {shortDigest(report.subject.evidenceDigest)}
            </dd>
          </div>
        </dl>
      </section>

      <section aria-labelledby="audit-timeline-heading">
        <div className="mb-2 flex items-end justify-between gap-3">
          <div>
            <h2
              className="text-sm font-semibold text-fg"
              id="audit-timeline-heading"
            >
              Workflow facts
            </h2>
            <p className="text-xs text-muted-foreground">
              Chronological, append-only domain history.
            </p>
          </div>
          <span className="font-mono text-xs text-muted-foreground">
            {report.facts.length}
          </span>
        </div>
        {report.facts.length === 0 ? (
          <div className="rounded border border-border bg-panel p-4 text-sm text-muted-foreground">
            No audited workflow facts have been recorded yet.
          </div>
        ) : (
          <ol className="space-y-2">
            {report.facts.map((fact) => (
              <li
                className="rounded border border-border bg-panel p-3"
                key={`${fact.sequence}:${fact.eventKind}:${fact.subjectId}`}
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <p className="text-sm font-medium text-fg">
                      {title(fact.eventKind)}
                    </p>
                    <p className="mt-0.5 font-mono text-[11px] text-muted-foreground">
                      #{fact.sequence} · {fact.subjectType}:{fact.subjectId}
                    </p>
                  </div>
                  <time
                    className="text-xs text-muted-foreground"
                    dateTime={fact.occurredAt}
                  >
                    {dateTime(fact.occurredAt)}
                  </time>
                </div>
                <div className="mt-2">
                  <FactBadges fact={fact} />
                </div>
                <dl className="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-xs">
                  <div className="flex gap-1">
                    <dt className="text-muted-foreground">Actor</dt>
                    <dd className="text-fg">{fact.actor.label}</dd>
                  </div>
                  {fact.revision ? (
                    <div className="flex gap-1">
                      <dt className="text-muted-foreground">Revision</dt>
                      <dd className="font-mono text-fg">{fact.revision}</dd>
                    </div>
                  ) : null}
                  {fact.payloadDigest ? (
                    <div className="flex min-w-0 gap-1">
                      <dt className="text-muted-foreground">Payload</dt>
                      <dd
                        className="truncate font-mono text-fg"
                        title={fact.payloadDigest}
                      >
                        {shortDigest(fact.payloadDigest)}
                      </dd>
                    </div>
                  ) : null}
                  {fact.validator ? (
                    <>
                      <div className="flex gap-1">
                        <dt className="text-muted-foreground">Validator</dt>
                        <dd className="text-fg">
                          {title(fact.validator.validatorKind)}
                        </dd>
                      </div>
                      {fact.validator.sampleCount != null ? (
                        <div className="flex gap-1">
                          <dt className="text-muted-foreground">Samples</dt>
                          <dd className="font-mono text-fg">
                            {fact.validator.sampleCount}
                          </dd>
                        </div>
                      ) : null}
                    </>
                  ) : null}
                </dl>
              </li>
            ))}
          </ol>
        )}
      </section>

      <section aria-labelledby="audit-exports-heading">
        <h2
          className="text-sm font-semibold text-fg"
          id="audit-exports-heading"
        >
          Export receipts
        </h2>
        <p className="text-xs text-muted-foreground">
          Append-only local receipts contain the report digest and export
          metadata only.
        </p>
        {report.priorExports.length === 0 ? (
          <p className="mt-2 rounded border border-border bg-panel p-3 text-xs text-muted-foreground">
            No prior audit exports.
          </p>
        ) : (
          <ul className="mt-2 space-y-2">
            {report.priorExports.map((receipt) => (
              <li
                className="flex flex-wrap items-center justify-between gap-2 rounded border border-border bg-panel p-3 text-xs"
                key={receipt.id}
              >
                <div className="min-w-0">
                  <p className="font-mono text-fg">{receipt.id}</p>
                  <p
                    className="mt-1 truncate font-mono text-[11px] text-muted-foreground"
                    title={receipt.reportDigest ?? receipt.failureCode ?? ""}
                  >
                    {receipt.reportDigest
                      ? shortDigest(receipt.reportDigest)
                      : `Rejected · ${receipt.failureCode ?? "UNKNOWN"}`}
                  </p>
                </div>
                <time
                  className="text-muted-foreground"
                  dateTime={receipt.createdAt}
                >
                  {dateTime(receipt.createdAt)}
                </time>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
