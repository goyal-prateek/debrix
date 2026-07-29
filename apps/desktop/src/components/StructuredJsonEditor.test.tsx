import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  beautifyJsonString,
  StructuredJsonEditor,
} from "./StructuredJsonEditor";

describe("StructuredJsonEditor", () => {
  it("beautifies JSON-encoded strings by default and offers raw mode", () => {
    const html = renderToStaticMarkup(
      <StructuredJsonEditor
        label="content"
        value={'[{"type":"function","function":{"name":"lookup"}}]'}
        onChange={() => undefined}
      />,
    );

    expect(html).toContain("JSON encoded");
    expect(html).toContain("beautified");
    expect(html).toContain("raw");
    expect(html).toContain("aria-pressed=\"true\"");
    expect(html).toContain("[\n  {");
    expect(html).toContain("&quot;type&quot;: &quot;function&quot;");
    expect(html).not.toContain('\\"type\\"');
  });

  it("formats only valid JSON objects and arrays", () => {
    expect(beautifyJsonString('{"amount_minor":12999}')).toBe(
      '{\n  "amount_minor": 12999\n}',
    );
    expect(beautifyJsonString("ordinary support text")).toBeNull();
    expect(beautifyJsonString('"a JSON scalar"')).toBeNull();
  });
});
