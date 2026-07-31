import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { SpanRow } from "../lib/types";
import { Waterfall } from "./Waterfall";

function span(index: number): SpanRow {
  return {
    spanId: index.toString(16).padStart(16, "0"),
    traceId: "0".repeat(32),
    parentSpanId: null,
    name: `span-${index}`,
    debrixKind: index === 0 ? "agent" : "tool",
    statusCode: 1,
    statusMessage: null,
    startTimeUnixNano: index * 10,
    endTimeUnixNano: index * 10 + 5,
    serviceName: "large-fixture",
  };
}

describe("Waterfall large-trace rendering", () => {
  it("keeps the rendered DOM bounded while exposing total row position", () => {
    const spans = Array.from({ length: 5_000 }, (_, index) => span(index));
    const html = renderToStaticMarkup(
      <Waterfall
        hasSelectedTrace
        onSelectSpan={() => undefined}
        selectedSpanId={spans[0].spanId}
        spans={spans}
      />,
    );

    expect(html.match(/data-waterfall-row/g)?.length).toBeLessThanOrEqual(30);
    expect(html).toContain('aria-label="Trace waterfall, 5000 spans"');
    expect(html).toContain('aria-setsize="5000"');
    expect(html).toContain("span 1 of 5000");
    expect(html).not.toContain("span-4999");
  });

  it("keeps one visible keyboard entry point when selection is offscreen", () => {
    const spans = Array.from({ length: 5_000 }, (_, index) => span(index));
    const html = renderToStaticMarkup(
      <Waterfall
        hasSelectedTrace
        onSelectSpan={() => undefined}
        selectedSpanId={spans[4_999].spanId}
        spans={spans}
      />,
    );

    expect(html.match(/tabindex="0"/g)).toHaveLength(1);
    expect(html).toMatch(
      /aria-label="span-0, span 1 of 5000"[^>]*tabindex="0"/,
    );
  });
});
