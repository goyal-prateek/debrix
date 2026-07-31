import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SupportCenter } from "./SupportCenter";

describe("SupportCenter", () => {
  it("discloses the sanitized boundary before diagnostics are loaded", () => {
    const html = renderToStaticMarkup(<SupportCenter />);

    expect(html).toContain("Diagnostics &amp; recovery center");
    expect(html).toContain("Refresh diagnostics");
    expect(html).toContain("never includes prompts");
    for (const unsafeControl of [
      "Upload database",
      "Paste token",
      "Private artifact URL",
      "Account ID",
      "Installation ID",
    ]) {
      expect(html).not.toContain(unsafeControl);
    }
  });
});
