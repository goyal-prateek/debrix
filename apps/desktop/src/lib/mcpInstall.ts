/** One-click / one-command MCP install helpers for Cursor, Claude Code, and Codex. */

import ports from "../../../../packages/ports.json";

export function defaultMcpUrl(): string {
  return `http://${ports.host}:${ports.mcpPort}/mcp`;
}

export function debrixMcpConfig(mcpUrl: string): { url: string } {
  return { url: mcpUrl };
}

function toBase64Utf8(value: string): string {
  // btoa is Latin-1 only; encode via percent-escaping for safety.
  return btoa(
    encodeURIComponent(value).replace(/%([0-9A-F]{2})/g, (_, hex) =>
      String.fromCharCode(parseInt(hex, 16)),
    ),
  );
}

/** `cursor://…/mcp/install?name=debrix&config=…` */
export function cursorMcpInstallLink(
  name = "debrix",
  config: Record<string, unknown> = debrixMcpConfig(defaultMcpUrl()),
): string {
  const encoded = toBase64Utf8(JSON.stringify(config));
  return `cursor://anysphere.cursor-deeplink/mcp/install?name=${encodeURIComponent(name)}&config=${encoded}`;
}

export function cursorMcpInstallLinkForUrl(mcpUrl: string, name = "debrix"): string {
  return cursorMcpInstallLink(name, debrixMcpConfig(mcpUrl));
}

/** Claude Code CLI — user-scoped HTTP MCP (paste in a terminal). */
export function claudeMcpAddCommand(mcpUrl: string): string {
  return `claude mcp add --transport http --scope user debrix ${mcpUrl}`;
}

/** Codex CLI — Streamable HTTP MCP (paste in a terminal). */
export function codexMcpAddCommand(mcpUrl: string): string {
  return `codex mcp add debrix --url ${mcpUrl}`;
}
