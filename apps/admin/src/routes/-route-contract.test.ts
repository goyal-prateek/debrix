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
  it("allows only the explicit authentication routes outside the protected layout", () => {
    const applicationRoutes = routeFiles(routesDirectory)
      .map((path) => relative(routesDirectory, path))
      .filter((path) => path.endsWith(".tsx") && !path.endsWith(".test.tsx"))
      .filter((path) => path !== "__root.tsx");

    const publicRoutes = applicationRoutes
      .filter((path) => !/^_authenticated(?:[./])/.test(path))
      .sort();

    expect(publicRoutes).toEqual([
      "auth.confirm.tsx",
      "forgot-password.tsx",
      "login.tsx",
      "reset-password.tsx",
    ]);
  });
});
