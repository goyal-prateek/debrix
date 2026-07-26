import { describe, expect, it } from "vitest";
import type { SpanRow } from "./types";
import { buildWaterfallTree, flattenWaterfall } from "./tree";

function span(
  spanId: string,
  parentSpanId: string | null,
  startTimeUnixNano: number,
): SpanRow {
  return {
    spanId,
    traceId: "trace",
    parentSpanId,
    name: spanId,
    debrixKind: spanId.includes("agent") ? "agent" : "llm",
    statusCode: 0,
    startTimeUnixNano,
    endTimeUnixNano: startTimeUnixNano + 1,
  };
}

describe("waterfall tree", () => {
  it("hides the entire descendant subtree of a collapsed span", () => {
    const roots = buildWaterfallTree([
      span("root-agent", null, 1),
      span("first-llm", "root-agent", 2),
      span("child-agent", "root-agent", 3),
      span("nested-llm", "child-agent", 4),
      span("sibling-agent", null, 5),
    ]);

    expect(
      flattenWaterfall(roots, new Set(["root-agent"])).map(
        (node) => node.span.spanId,
      ),
    ).toEqual(["root-agent", "sibling-agent"]);

    expect(
      flattenWaterfall(roots, new Set(["child-agent"])).map(
        (node) => node.span.spanId,
      ),
    ).toEqual([
      "root-agent",
      "first-llm",
      "child-agent",
      "sibling-agent",
    ]);
  });
});
