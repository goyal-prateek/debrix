import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import type { BranchWorkspaceNode, ExperimentSession } from "../lib/types";
import { BreakpointSummaryList } from "./BreakpointSummaryList";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  session: ExperimentSession;
};

export function ExperimentBreakpointSummary({ session }: Props) {
  const [workspace, setWorkspace] = useState<BranchWorkspaceNode | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    setWorkspace(null);
    setError(null);
    void invoke<BranchWorkspaceNode>("get_branch_workspace_node", {
      input: {
        failureId: session.failureId,
        branchId: session.branch.id,
      },
    })
      .then((next) => {
        if (current) setWorkspace(next);
      })
      .catch((value) => {
        if (!current) return;
        const structured = coerceFailureServiceError(value);
        const presented = structured
          ? presentFailureError(structured)
          : presentUnknownFailureError();
        setError(`${presented.title} ${presented.message}`);
      });
    return () => {
      current = false;
    };
  }, [session.branch.id, session.failureId, session.latestAttempt?.id]);

  return (
    <section className="mt-4" aria-labelledby={`breakpoints-${session.id}`}>
      <h4
        id={`breakpoints-${session.id}`}
        className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
      >
        Breakpoint summary
      </h4>
      <p className="mt-1 text-[11px] text-muted-foreground">
        Open a step to inspect the exact content used in this run.
      </p>
      {error ? (
        <StatusBanner tone="warning" className="mt-2">
          {error}
        </StatusBanner>
      ) : null}
      <BreakpointSummaryList session={session} workspace={workspace} />
    </section>
  );
}
