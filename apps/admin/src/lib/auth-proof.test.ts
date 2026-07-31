import { readFileSync } from "node:fs";
import { join } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import {
  clearAdminAuthProof,
  peekAdminAuthProof,
} from "./auth-proof";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("admin email-link proof boundary", () => {
  it("keeps a valid proof in memory and clears it explicitly", () => {
    const memoryWindow = {
      __DEBRIX_ADMIN_AUTH_PROOF__: {
        flow: "PASSWORD_RECOVERY",
        kind: "PROVIDER_PROOF",
        value: "p".repeat(64),
      },
    };
    vi.stubGlobal("window", memoryWindow);

    expect(peekAdminAuthProof()).toEqual(memoryWindow.__DEBRIX_ADMIN_AUTH_PROOF__);
    clearAdminAuthProof();
    expect(peekAdminAuthProof()).toBeNull();
  });

  it("rejects malformed in-memory proofs", () => {
    vi.stubGlobal("window", {
      __DEBRIX_ADMIN_AUTH_PROOF__: {
        flow: "UNKNOWN",
        kind: "PROVIDER_PROOF",
        value: "p".repeat(64),
      },
    });
    expect(peekAdminAuthProof()).toBeNull();
  });

  it("accepts an invite proof without persisting it", () => {
    const memoryWindow = {
      __DEBRIX_ADMIN_AUTH_PROOF__: {
        flow: "ADMIN_INVITE",
        kind: "TOKEN_HASH",
        value: "i".repeat(64),
      },
    };
    vi.stubGlobal("window", memoryWindow);
    expect(peekAdminAuthProof()).toEqual(memoryWindow.__DEBRIX_ADMIN_AUTH_PROOF__);
  });

  it("scrubs fragments before the application bundle and never persists proofs", () => {
    const root = join(import.meta.dirname, "../..");
    const html = readFileSync(join(root, "index.html"), "utf8");
    const bootstrap = readFileSync(join(root, "public/theme-init.js"), "utf8");

    expect(html.indexOf("/theme-init.js")).toBeGreaterThan(-1);
    expect(html.indexOf("/theme-init.js")).toBeLessThan(
      html.indexOf("/src/main.tsx"),
    );
    expect(bootstrap.indexOf("window.history.replaceState")).toBeGreaterThan(-1);
    expect(bootstrap.indexOf("window.history.replaceState")).toBeLessThan(
      bootstrap.indexOf("localStorage.getItem"),
    );
    const proofCapture = bootstrap.slice(
      bootstrap.indexOf("const providerProof"),
      bootstrap.indexOf("window.history.replaceState"),
    );
    expect(proofCapture).not.toMatch(
      /localStorage|sessionStorage|document\.cookie|fetch\(/,
    );
  });
});
