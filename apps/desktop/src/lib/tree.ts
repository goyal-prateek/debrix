import type { SpanRow, WaterfallNode } from "./types";

/** Build a depth-annotated forest from flat parent-linked spans. */
export function buildWaterfallTree(spans: SpanRow[]): WaterfallNode[] {
  const byId = new Map<string, WaterfallNode>();
  for (const span of spans) {
    byId.set(span.spanId, { span, depth: 0, children: [] });
  }

  const roots: WaterfallNode[] = [];
  for (const node of byId.values()) {
    const parentId = node.span.parentSpanId;
    if (parentId && byId.has(parentId)) {
      byId.get(parentId)!.children.push(node);
    } else {
      roots.push(node);
    }
  }

  const sortRecursive = (nodes: WaterfallNode[]) => {
    nodes.sort(
      (a, b) =>
        a.span.startTimeUnixNano - b.span.startTimeUnixNano ||
        a.span.spanId.localeCompare(b.span.spanId),
    );
    for (const n of nodes) sortRecursive(n.children);
  };
  sortRecursive(roots);

  const assignDepth = (nodes: WaterfallNode[], depth: number) => {
    for (const n of nodes) {
      n.depth = depth;
      assignDepth(n.children, depth + 1);
    }
  };
  assignDepth(roots, 0);

  return roots;
}

/** Depth-first flatten for rendering, omitting descendants of collapsed nodes. */
export function flattenWaterfall(
  roots: WaterfallNode[],
  collapsedSpanIds: ReadonlySet<string> = new Set(),
): WaterfallNode[] {
  const out: WaterfallNode[] = [];
  const walk = (nodes: WaterfallNode[]) => {
    for (const n of nodes) {
      out.push(n);
      if (!collapsedSpanIds.has(n.span.spanId)) {
        walk(n.children);
      }
    }
  };
  walk(roots);
  return out;
}
