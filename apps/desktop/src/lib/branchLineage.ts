import type { BranchGraph, BranchGraphNode, BranchId } from "./types";

export const ORIGINAL_LINEAGE_ID = "original" as const;
export type LineageId = typeof ORIGINAL_LINEAGE_ID | BranchId;

export type LineageNode = {
  id: LineageId;
  parentId: LineageId | null;
  level: number;
  graphNode: BranchGraphNode | null;
  children: LineageId[];
  orphaned: boolean;
};

export type LineageModel = {
  rootId: typeof ORIGINAL_LINEAGE_ID;
  nodes: Map<LineageId, LineageNode>;
};

function compareNodes(left: BranchGraphNode, right: BranchGraphNode): number {
  return (
    left.branch.createdAt.localeCompare(right.branch.createdAt) ||
    left.branch.id.localeCompare(right.branch.id)
  );
}

export function buildLineage(graph: BranchGraph): LineageModel {
  const nodes = new Map<LineageId, LineageNode>();
  nodes.set(ORIGINAL_LINEAGE_ID, {
    id: ORIGINAL_LINEAGE_ID,
    parentId: null,
    level: 1,
    graphNode: null,
    children: [],
    orphaned: false,
  });
  const sorted = [...graph.nodes].sort(compareNodes);
  const source = new Map(sorted.map((node) => [node.branch.id, node]));

  const add = (graphNode: BranchGraphNode, visiting: Set<BranchId>): void => {
    const id = graphNode.branch.id;
    if (nodes.has(id)) return;
    if (visiting.has(id)) {
      nodes.set(id, {
        id,
        parentId: ORIGINAL_LINEAGE_ID,
        level: 2,
        graphNode,
        children: [],
        orphaned: true,
      });
      return;
    }
    visiting.add(id);
    const requestedParent = graphNode.branch.parentBranchId;
    const parentGraphNode = requestedParent
      ? source.get(requestedParent)
      : undefined;
    if (parentGraphNode) add(parentGraphNode, visiting);
    const parentId =
      requestedParent && nodes.has(requestedParent)
        ? requestedParent
        : ORIGINAL_LINEAGE_ID;
    const parent = nodes.get(parentId)!;
    nodes.set(id, {
      id,
      parentId,
      level: parent.level + 1,
      graphNode,
      children: [],
      orphaned: Boolean(requestedParent && !parentGraphNode),
    });
    visiting.delete(id);
  };

  for (const node of sorted) add(node, new Set());
  for (const node of nodes.values()) {
    if (node.parentId) nodes.get(node.parentId)?.children.push(node.id);
  }
  for (const node of nodes.values()) {
    node.children.sort((left, right) => {
      const leftNode = nodes.get(left)?.graphNode;
      const rightNode = nodes.get(right)?.graphNode;
      if (!leftNode || !rightNode) return String(left).localeCompare(String(right));
      return compareNodes(leftNode, rightNode);
    });
  }
  return { rootId: ORIGINAL_LINEAGE_ID, nodes };
}

export function visibleLineage(
  model: LineageModel,
  expanded: ReadonlySet<LineageId>,
): LineageId[] {
  const visible: LineageId[] = [];
  const visit = (id: LineageId): void => {
    visible.push(id);
    if (!expanded.has(id)) return;
    for (const child of model.nodes.get(id)?.children ?? []) visit(child);
  };
  visit(model.rootId);
  return visible;
}

export function lineagePath(
  model: LineageModel,
  id: LineageId,
): LineageId[] {
  const path: LineageId[] = [];
  const seen = new Set<LineageId>();
  let current: LineageId | null = model.nodes.has(id) ? id : model.rootId;
  while (current && !seen.has(current)) {
    seen.add(current);
    path.unshift(current);
    current = model.nodes.get(current)?.parentId ?? null;
  }
  return path[0] === model.rootId ? path : [model.rootId];
}

export function expandSelectedLineage(
  model: LineageModel,
  expanded: ReadonlySet<LineageId>,
  selectedId: LineageId,
): Set<LineageId> {
  const next = new Set(expanded);
  for (const id of lineagePath(model, selectedId)) next.add(id);
  return next;
}

export type TreeNavigationResult = {
  focusId: LineageId;
  expanded: Set<LineageId>;
};

export function navigateLineageTree(
  model: LineageModel,
  expanded: ReadonlySet<LineageId>,
  focusId: LineageId,
  key: "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home" | "End",
): TreeNavigationResult {
  const nextExpanded = new Set(expanded);
  const visible = visibleLineage(model, nextExpanded);
  const current = model.nodes.get(focusId) ?? model.nodes.get(model.rootId)!;
  const index = Math.max(0, visible.indexOf(current.id));
  if (key === "Home") return { focusId: visible[0], expanded: nextExpanded };
  if (key === "End") {
    return { focusId: visible[visible.length - 1], expanded: nextExpanded };
  }
  if (key === "ArrowUp") {
    return {
      focusId: visible[Math.max(0, index - 1)],
      expanded: nextExpanded,
    };
  }
  if (key === "ArrowDown") {
    return {
      focusId: visible[Math.min(visible.length - 1, index + 1)],
      expanded: nextExpanded,
    };
  }
  if (key === "ArrowRight" && current.children.length > 0) {
    if (!nextExpanded.has(current.id)) {
      nextExpanded.add(current.id);
      return { focusId: current.id, expanded: nextExpanded };
    }
    return { focusId: current.children[0], expanded: nextExpanded };
  }
  if (key === "ArrowLeft") {
    if (nextExpanded.has(current.id) && current.children.length > 0) {
      nextExpanded.delete(current.id);
      return { focusId: current.id, expanded: nextExpanded };
    }
    return {
      focusId: current.parentId ?? current.id,
      expanded: nextExpanded,
    };
  }
  return { focusId: current.id, expanded: nextExpanded };
}
