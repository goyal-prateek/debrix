export type ListenerStatus = {
  listening: boolean;
  port: number;
  addr: string;
  url: string;
  lastError?: string | null;
  busy: boolean;
};

export type PortsStatus = {
  otlp: ListenerStatus;
  mcp: ListenerStatus;
  needsClientUpdate: boolean;
};

export function hasPortProblem(status: PortsStatus | null): boolean {
  return Boolean(
    status?.otlp.busy ||
      status?.mcp.busy ||
      status?.otlp.lastError ||
      status?.mcp.lastError,
  );
}

export function shouldShowPortRetry(
  status: PortsStatus | null,
  portsDirty: boolean,
): boolean {
  return hasPortProblem(status) && !portsDirty;
}

export function mcpConfigJson(mcpUrl: string, style: "cursor" | "claude"): string {
  if (style === "claude") {
    return `{
  "mcpServers": {
    "debrix": {
      "type": "http",
      "url": "${mcpUrl}"
    }
  }
}`;
  }
  return `{
  "mcpServers": {
    "debrix": {
      "url": "${mcpUrl}"
    }
  }
}`;
}

export function otlpEnvSnippet(otlpUrl: string): string {
  return `export DEBRIX_OTLP_ENDPOINT=${otlpUrl}`;
}

export function otlpConfigureSnippet(otlpUrl: string): string {
  return `configure(endpoint="${otlpUrl}")`;
}
