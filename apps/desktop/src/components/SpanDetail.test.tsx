import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { SpanDetail as SpanDetailData } from "../lib/types";
import { SpanDetail } from "./SpanDetail";

describe("SpanDetail payload presentation", () => {
  it("shows decoded LLM JSON and an active Beautify control in Details", () => {
    const detail: SpanDetailData = {
      span: {
        spanId: "span-1",
        traceId: "trace-1",
        name: "decide_support_resolution",
        debrixKind: "llm",
        statusCode: 0,
        startTimeUnixNano: 1,
        endTimeUnixNano: 2,
        serviceName: "debrix-real-demo-support",
      },
      attributes: [
        {
          key: "debrix.response",
          value: JSON.stringify({
            content: '{"resolution":"manual_review","reason":"too large"}',
            model: "provider/model",
          }),
        },
      ],
      events: [],
    };

    const html = renderToStaticMarkup(
      <SpanDetail detail={detail} loading={false} onClose={() => undefined} />,
    );

    expect(html).toContain("Beautify");
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain("&quot;resolution&quot;: &quot;manual_review&quot;");
    expect(html).not.toContain("\\&quot;resolution\\&quot;");
  });
});
