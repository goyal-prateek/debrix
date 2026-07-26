import { describe, expect, it } from "vitest";
import type { BranchGraph, BranchGraphNode, BranchId } from "./types";
import {
  buildLineage,
  expandSelectedLineage,
  navigateLineageTree,
  ORIGINAL_LINEAGE_ID,
  visibleLineage,
  type LineageId,
} from "./branchLineage";

function node(
  id: string,
  parentBranchId: string | null,
  createdAt: string,
): BranchGraphNode {
  return {
    branch: {
      id: id as BranchId,
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      parentBranchId: parentBranchId as BranchId | null,
      depth: parentBranchId ? 2 : 1,
      baselineKind: parentBranchId ? "branch_result" : "original",
      baselineSnapshotId: `snapshot_${id}`,
      baselineDigest: "a".repeat(64),
      title: id,
      hypothesis: `Hypothesis ${id}`,
      changeSummary: null,
      constants: {},
      interventionMode: "controlled",
      interventionCount: 1,
      skippedBoundaryCount: 0,
      version: 1,
      createdAt,
      updatedAt: createdAt,
      boundaryRules: [],
    },
    latestAttempt: null,
    latestProvenance: null,
    latestOccurrenceState: null,
    latestAssessment: null,
    findingCount: 0,
    compareToParentSnapshotId: `snapshot_${parentBranchId ?? "original"}`,
    compareToOriginalSnapshotId: "snapshot_original",
  };
}

function graph(nodes: BranchGraphNode[]): BranchGraph {
  return {
    failureId: "failure_01arz3ndektsv4rrffq69g5fav",
    originalSnapshotId: "snapshot_original",
    originalSnapshotDigest: "b".repeat(64),
    nodes,
  };
}

describe("branch lineage", () => {
  it("roots siblings and arbitrary-depth children under Original", () => {
    const first = node("branch_01arz3ndektsv4rrffq69g5faa", null, "2026-01-01");
    const second = node("branch_01arz3ndektsv4rrffq69g5fab", null, "2026-01-02");
    const child = node(
      "branch_01arz3ndektsv4rrffq69g5fac",
      first.branch.id,
      "2026-01-03",
    );
    const model = buildLineage(graph([child, second, first]));

    expect(model.nodes.get(ORIGINAL_LINEAGE_ID)?.children).toEqual([
      first.branch.id,
      second.branch.id,
    ]);
    expect(model.nodes.get(child.branch.id)).toMatchObject({
      parentId: first.branch.id,
      level: 3,
      orphaned: false,
    });
  });

  it("keeps corrupt missing-parent nodes visible and marked orphaned", () => {
    const orphan = node(
      "branch_01arz3ndektsv4rrffq69g5fad",
      "branch_01arz3ndektsv4rrffq69g5faz",
      "2026-01-01",
    );
    const model = buildLineage(graph([orphan]));
    expect(model.nodes.get(orphan.branch.id)).toMatchObject({
      parentId: ORIGINAL_LINEAGE_ID,
      orphaned: true,
    });
  });

  it("expands only the selected lineage and flattens visible nodes", () => {
    const parent = node("branch_01arz3ndektsv4rrffq69g5faa", null, "2026-01-01");
    const sibling = node("branch_01arz3ndektsv4rrffq69g5fab", null, "2026-01-02");
    const child = node(
      "branch_01arz3ndektsv4rrffq69g5fac",
      parent.branch.id,
      "2026-01-03",
    );
    const model = buildLineage(graph([parent, sibling, child]));
    const expanded = expandSelectedLineage(model, new Set(), child.branch.id);
    expect(visibleLineage(model, expanded)).toEqual([
      ORIGINAL_LINEAGE_ID,
      parent.branch.id,
      child.branch.id,
      sibling.branch.id,
    ]);
  });

  it("implements the ARIA tree arrow, home, and end navigation model", () => {
    const parent = node("branch_01arz3ndektsv4rrffq69g5faa", null, "2026-01-01");
    const sibling = node("branch_01arz3ndektsv4rrffq69g5fab", null, "2026-01-02");
    const child = node(
      "branch_01arz3ndektsv4rrffq69g5fac",
      parent.branch.id,
      "2026-01-03",
    );
    const model = buildLineage(graph([parent, sibling, child]));
    let expanded: Set<LineageId> = new Set([ORIGINAL_LINEAGE_ID]);

    let result = navigateLineageTree(
      model,
      expanded,
      parent.branch.id,
      "ArrowRight",
    );
    expect(result.focusId).toBe(parent.branch.id);
    expect(result.expanded.has(parent.branch.id)).toBe(true);
    result = navigateLineageTree(
      model,
      result.expanded,
      parent.branch.id,
      "ArrowRight",
    );
    expect(result.focusId).toBe(child.branch.id);
    result = navigateLineageTree(
      model,
      result.expanded,
      child.branch.id,
      "ArrowLeft",
    );
    expect(result.focusId).toBe(parent.branch.id);
    result = navigateLineageTree(
      model,
      result.expanded,
      parent.branch.id,
      "ArrowDown",
    );
    expect(result.focusId).toBe(child.branch.id);
    result = navigateLineageTree(
      model,
      result.expanded,
      child.branch.id,
      "End",
    );
    expect(result.focusId).toBe(sibling.branch.id);
    result = navigateLineageTree(
      model,
      result.expanded,
      sibling.branch.id,
      "Home",
    );
    expect(result.focusId).toBe(ORIGINAL_LINEAGE_ID);
    expanded = result.expanded;
    expect(expanded.has(ORIGINAL_LINEAGE_ID)).toBe(true);
  });
});
