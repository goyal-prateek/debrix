import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { BranchBoundaryRule, BranchDecision } from "../lib/types";
import { BoundaryValueComparison } from "./BoundaryValueComparison";

const rule = {
  boundaryKind: "model_output",
  recordedValue: {
    value: {
      content: '{"resolution":"manual_review"}',
    },
  },
  descriptor: {},
} as BranchBoundaryRule;

const decision = {
  provenance: "recorded",
  payload: {
    value: {
      content: '{"resolution":"manual_review"}',
    },
  },
} as BranchDecision;

describe("BoundaryValueComparison", () => {
  it("stacks the inline comparison and offers an accessible expanded view", () => {
    const html = renderToStaticMarkup(
      <BoundaryValueComparison
        boundaryKind="model_output"
        rule={rule}
        decision={decision}
      />,
    );

    expect(html).toContain("Expand comparison");
    expect(html).toContain("Downstream Live");
    expect(html).toContain(
      "&quot;resolution&quot;: &quot;manual_review&quot;",
    );
    expect(html).not.toContain('\\"resolution\\"');
  });
});
