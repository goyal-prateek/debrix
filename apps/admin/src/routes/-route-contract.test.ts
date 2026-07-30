import { readdirSync } from "node:fs";
import { join, relative } from "node:path";

import { describe, expect, it } from "vitest";

const routesDirectory = join(import.meta.dirname);

function routeFiles(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    return entry.isDirectory() ? routeFiles(path) : [path];
  });
}

describe("admin route authentication boundary", () => {
  it("allows only /login outside the authenticated layout", () => {
    const applicationRoutes = routeFiles(routesDirectory)
      .map((path) => relative(routesDirectory, path))
      .filter((path) => path.endsWith(".tsx") && !path.endsWith(".test.tsx"))
      .filter((path) => path !== "__root.tsx");

    const publicRoutes = applicationRoutes.filter(
      (path) =>
        path !== "login.tsx" && !/^_authenticated(?:[./])/.test(path),
    );

    expect(publicRoutes).toEqual([]);
    expect(applicationRoutes).toContain("login.tsx");
  });
});
