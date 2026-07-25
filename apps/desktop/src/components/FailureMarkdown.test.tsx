import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { FailureMarkdown } from "./FailureMarkdown";

describe("FailureMarkdown", () => {
  it("renders safe GFM while suppressing raw HTML and remote images", () => {
    const html = renderToStaticMarkup(
      <FailureMarkdown
        source={[
          "<script>unsafe()</script>",
          "![remote](https://example.com/image.png)",
          "~~obsolete~~",
          "- [ ] inspect the trace",
          "",
          "| Signal | Value |",
          "| --- | --- |",
          "| status | failed |",
        ].join("\n")}
      />,
    );
    expect(html).not.toContain("<script");
    expect(html).not.toContain("<img");
    expect(html).toContain("<del>obsolete</del>");
    expect(html).toContain('type="checkbox"');
    expect(html).toContain("disabled");
    expect(html).toContain("<table");
  });

  it("only creates activated links for HTTP(S) targets", () => {
    const html = renderToStaticMarkup(
      <FailureMarkdown
        source="[web](https://debrix.dev) [unsafe](javascript:alert(1))"
      />,
    );
    expect(html).toContain('href="https://debrix.dev"');
    expect(html).not.toContain("javascript:");
  });
});
