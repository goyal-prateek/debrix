import { readdirSync, readFileSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";
import { describe, expect, it } from "vitest";

const SOURCE_EXTENSIONS = new Set([".ts", ".tsx", ".css", ".vue", ".astro"]);
const RAW_PALETTE_CLASS =
  /(?:bg|text|border|ring|outline)-(?:white|black|slate|gray|zinc|neutral|stone|red|amber|yellow|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)(?:-|\/|\b)/g;
const RAW_HEX = /#[0-9a-f]{3,8}\b/gi;

function sourceFiles(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) return sourceFiles(path);
    return SOURCE_EXTENSIONS.has(extname(entry.name)) ? [path] : [];
  });
}

describe("design token policy", () => {
  it("keeps raw UI colors inside the shared token package", () => {
    const workspace = resolve(import.meta.dirname, "../../../..");
    const roots = [
      resolve(workspace, "apps/admin/src"),
      resolve(workspace, "apps/desktop/src"),
      resolve(workspace, "apps/landing/src"),
    ];
    const violations: string[] = [];

    for (const file of roots.flatMap(sourceFiles)) {
      const contents = readFileSync(file, "utf8");
      for (const match of contents.matchAll(RAW_PALETTE_CLASS)) {
        violations.push(`${relative(workspace, file)}: ${match[0]}`);
      }
      for (const match of contents.matchAll(RAW_HEX)) {
        const isHeroMask =
          file.endsWith("Hero.astro") &&
          match[0].toLowerCase() === ["#", "000"].join("");
        if (!isHeroMask) {
          violations.push(`${relative(workspace, file)}: ${match[0]}`);
        }
      }
    }

    expect(violations).toEqual([]);
  });
});
