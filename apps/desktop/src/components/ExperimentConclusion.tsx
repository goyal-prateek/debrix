import { invoke } from "@tauri-apps/api/core";
import { Check, Lightbulb } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type {
  BranchComparison,
  BranchFindingEvidence,
  BranchWorkspaceNode,
  ExperimentSession,
  FailureId,
} from "../lib/types";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  failureId: FailureId;
  session: ExperimentSession;
};

function safeMessage(value: unknown): string {
  const structured = coerceFailureServiceError(value);
  const presented = structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
  return `${presented.title} ${presented.message}`;
}

function findingEvidence(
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

export function ExperimentConclusion({ failureId, session }: Props) {
  const [workspace, setWorkspace] = useState<BranchWorkspaceNode | null>(null);
  const [comparison, setComparison] = useState<BranchComparison | null>(null);
  const [body, setBody] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [nextWorkspace, nextComparison] = await Promise.all([
        invoke<BranchWorkspaceNode>("get_branch_workspace_node", {
          input: { failureId, branchId: session.branch.id },
        }),
        invoke<BranchComparison>("get_branch_comparison", {
          input: {
            failureId,
            branchId: session.branch.id,
            target: session.branch.parentBranchId ? "parent" : "original",
          },
        }),
      ]);
      setWorkspace(nextWorkspace);
      setComparison(nextComparison);
      setError(null);
    } catch (value) {
      setError(safeMessage(value));
    }
  }, [failureId, session.branch.id, session.branch.parentBranchId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const evidence = useMemo(
    () =>
      workspace && comparison
        ? findingEvidence(comparison, workspace)
        : null,
    [comparison, workspace],
  );

  const save = async () => {
    if (!evidence || !body.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("create_branch_finding", {
        input: {
          branchId: session.branch.id,
          body: body.trim(),
          evidence,
        },
      });
      setBody("");
      await refresh();
    } catch (value) {
      setError(safeMessage(value));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section
      className="mt-4 rounded-md border border-border bg-bg p-3"
      aria-labelledby={`experiment-conclusion-${session.id}`}
    >
      <div className="flex items-start gap-2">
        <Lightbulb
          size={15}
          className="mt-0.5 shrink-0 text-verify"
          aria-hidden
        />
        <div className="min-w-0 flex-1">
          <h4
            id={`experiment-conclusion-${session.id}`}
            className="text-xs font-semibold text-fg"
          >
            What we learned{" "}
            <span className="font-normal text-muted-foreground">(optional)</span>
          </h4>
          <p className="mt-1 text-[11px] text-muted-foreground">
            Save one bounded conclusion tied to this exact comparison.
          </p>
        </div>
      </div>

      {workspace?.findings.length ? (
        <ul className="mt-3 space-y-2">
          {workspace.findings.map((finding) => (
            <li
              key={finding.id}
              className="flex items-start gap-2 rounded border border-border bg-panel px-3 py-2 text-xs text-fg"
            >
              <Check
                size={13}
                className="mt-0.5 shrink-0 text-verify"
                aria-hidden
              />
              <span>{finding.body}</span>
            </li>
          ))}
        </ul>
      ) : null}

      <label className="mt-3 block">
        <span className="sr-only">What we learned</span>
        <textarea
          rows={3}
          value={body}
          disabled={busy}
          placeholder="Correcting the coordinator amount changes the live model decision."
          className="w-full resize-y rounded-md border border-input bg-control px-3 py-2 text-sm text-fg outline-none focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
          onChange={(event) => setBody(event.currentTarget.value)}
        />
      </label>
      <div className="mt-2 flex items-center justify-between gap-3">
        <p className="text-[11px] text-muted-foreground">
          {evidence
            ? "Comparison evidence is ready."
            : "Preparing comparison evidence…"}
        </p>
        <Button
          size="sm"
          disabled={busy || !evidence || !body.trim()}
          onClick={() => void save()}
        >
          {busy ? "Saving…" : "Save conclusion"}
        </Button>
      </div>
      {error ? (
        <StatusBanner tone="warning" className="mt-3">
          {error}
        </StatusBanner>
      ) : null}
    </section>
  );
}
