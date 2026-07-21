import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

describe("pre-mount theme bootstrap", () => {
  const html = readFileSync(
    resolve(import.meta.dirname, "../../index.html"),
    "utf8",
  );

  it("runs before the React entrypoint", () => {
    expect(html.indexOf('var key = "debrix.color-scheme"')).toBeGreaterThan(-1);
    expect(html.indexOf('var key = "debrix.color-scheme"')).toBeLessThan(
      html.indexOf('src="/src/main.tsx"'),
    );
  });

  it("defaults to system and migrates the legacy key", () => {
    expect(html).toContain('var legacyKey = "debrix.theme"');
    expect(html).toContain(': "system";');
    expect(html).toContain("localStorage.removeItem(legacyKey)");
  });

  it("applies theme identity and resolved color scheme separately", () => {
    expect(html).toContain('root.dataset.theme = "debrix"');
    expect(html).toContain("root.dataset.colorScheme = scheme");
  });
});
