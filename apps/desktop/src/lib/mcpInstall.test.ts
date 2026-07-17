import { describe, expect, it } from "vitest";
import {
  claudeMcpAddCommand,
  codexMcpAddCommand,
  cursorMcpInstallLink,
  cursorMcpInstallLinkForUrl,
  debrixMcpConfig,
} from "./mcpInstall";

describe("mcpInstall", () => {
  const url = "http://127.0.0.1:17419/mcp";

  it("builds a cursor:// deeplink with base64 config", () => {
    const link = cursorMcpInstallLinkForUrl(url);
    expect(link.startsWith("cursor://anysphere.cursor-deeplink/mcp/install?")).toBe(
      true,
    );
    expect(link).toContain("name=debrix");
    expect(link).toContain("config=");
  });

  it("round-trips the Cursor transport config", () => {
    const link = cursorMcpInstallLink("debrix", debrixMcpConfig(url));
    const configParam = new URL(link.replace("cursor://", "https://")).searchParams.get(
      "config",
    );
    expect(configParam).toBeTruthy();
    const json = JSON.parse(atob(configParam!)) as { url: string };
    expect(json.url).toBe(url);
  });

  it("builds Claude Code and Codex add commands", () => {
    expect(claudeMcpAddCommand(url)).toBe(
      `claude mcp add --transport http --scope user debrix ${url}`,
    );
    expect(codexMcpAddCommand(url)).toBe(`codex mcp add debrix --url ${url}`);
  });
});
