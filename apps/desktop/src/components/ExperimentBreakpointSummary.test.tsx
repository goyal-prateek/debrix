import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  BRANCH_INSPECTOR_WORKSPACE_FIXTURE,
  BRANCH_LLM_FIXTURE,
} from "../lib/branchFixtures";
import type {
  BranchWorkspaceNode,
  ExperimentSession,
} from "../lib/types";
import { BreakpointSummaryList } from "./BreakpointSummaryList";

function session(changed: boolean): ExperimentSession {
  const attempt = BRANCH_INSPECTOR_WORKSPACE_FIXTURE.attempts[0].attempt;
  const rule = BRANCH_LLM_FIXTURE.boundaryRules[0];
  return {
    id: "experiment_01arz3ndektsv4rrffq69g5fac",
    failureId: BRANCH_LLM_FIXTURE.failureId,
    branch: BRANCH_LLM_FIXTURE,
    expectedEffect: "The model should use the corrected messages.",
    status: "promoted",
    latestAttempt: attempt,
    interventions: [
      {
        boundaryRuleId: rule.id,
        boundaryKind: rule.boundaryKind,
        operationKind: rule.operationKind,
        operationName: rule.operationName,
        sequenceIndex: rule.sequenceIndex,
        decisionKind: "invoke",
        provenance: changed ? "edited" : "recorded",
        changed,
      },
    ],
    selectedBreakpointCount: 1,
    editedBreakpointCount: changed ? 1 : 0,
    skippedBoundaryRuleIds: [],
    version: 1,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:04:00.000Z",
    promotedAt: "2026-07-26T00:04:00.000Z",
    discardedAt: null,
  };
}

describe("BreakpointSummaryList", () => {
  it("opens edited steps with before and applied values", () => {
    const html = renderToStaticMarkup(
      <BreakpointSummaryList
        session={session(true)}
        workspace={BRANCH_INSPECTOR_WORKSPACE_FIXTURE}
      />,
    );

    expect(html).toContain("<details");
    expect(html).toContain("Before edit");
    expect(html).toContain("Applied edit");
    expect(html).toContain("Use the approved destination tools.");
    expect(html).toContain("Use only the approved destination tools.");
  });

  it("shows one content value for an unchanged step", () => {
    const recorded = BRANCH_LLM_FIXTURE.boundaryRules[0].recordedValue;
    const workspace = {
      ...BRANCH_INSPECTOR_WORKSPACE_FIXTURE,
      attempts: [
        {
          ...BRANCH_INSPECTOR_WORKSPACE_FIXTURE.attempts[0],
          occurrences: [
            {
              ...BRANCH_INSPECTOR_WORKSPACE_FIXTURE.attempts[0].occurrences[0],
              decision: {
                ...BRANCH_INSPECTOR_WORKSPACE_FIXTURE.attempts[0].occurrences[0]
                  .decision!,
                provenance: "recorded" as const,
                payload: recorded,
              },
            },
          ],
        },
      ],
    } satisfies BranchWorkspaceNode;
    const html = renderToStaticMarkup(
      <BreakpointSummaryList
        session={session(false)}
        workspace={workspace}
      />,
    );

    expect(html).toContain("Content used");
    expect(html).toContain("Use the approved destination tools.");
    expect(html).not.toContain("Before edit");
    expect(html).not.toContain("Applied edit");
  });
});
