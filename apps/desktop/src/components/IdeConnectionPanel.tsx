import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronDown, ChevronRight, RefreshCw } from "lucide-react";
import {
  CLAUDE_PLUGIN_INSTALL,
  CODEX_PLUGIN_INSTALL,
  CURSOR_PLUGIN_INSTALL,
  claudeMcpAddCommand,
  codexMcpAddCommand,
  cursorMcpInstallLinkForUrl,
} from "../lib/mcpInstall";
import {
  hasPortProblem,
  mcpConfigJson,
  otlpConfigureSnippet,
  otlpEnvSnippet,
  shouldShowPortRetry,
  type PortsStatus,
} from "../lib/ports";

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

type Props = {
  /** When true, emphasize the ports editor (e.g. from the global banner). */
  highlightPorts?: boolean;
  /** Clear banner deep-link highlight after save / find free / consume. */
  onHighlightConsumed?: () => void;
};

const softBtn =
  "cursor-pointer rounded border border-border-strong px-3 py-2 text-sm text-fg transition-colors duration-150 hover:border-ring disabled:cursor-not-allowed disabled:opacity-40";
const softBtnSm =
  "cursor-pointer rounded border border-border px-2.5 py-1.5 text-xs text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg disabled:cursor-not-allowed disabled:opacity-40";

export function IdeConnectionPanel({
  highlightPorts = false,
  onHighlightConsumed,
}: Props) {
  const [status, setStatus] = useState<PortsStatus | null>(null);
  const [otlpDraft, setOtlpDraft] = useState("");
  const [mcpDraft, setMcpDraft] = useState("");
  const [copied, setCopied] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionHint, setActionHint] = useState<string | null>(null);
  const [portsError, setPortsError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [howOpen, setHowOpen] = useState(false);
  const [pluginsOpen, setPluginsOpen] = useState(false);
  const [manualOpen, setManualOpen] = useState(false);
  const draftRef = useRef({ otlp: "", mcp: "" });
  draftRef.current = { otlp: otlpDraft, mcp: mcpDraft };
  const portsSectionRef = useRef<HTMLElement | null>(null);

  const applyStatus = useCallback((next: PortsStatus, source: string) => {
    const draftsEmpty =
      draftRef.current.otlp === "" && draftRef.current.mcp === "";
    // Poll must not clobber in-progress edits; sync drafts only on
    // initial load or explicit actions (save / find free / dismiss).
    const shouldSyncDrafts = source !== "poll" || draftsEmpty;
    setStatus(next);
    if (shouldSyncDrafts) {
      setOtlpDraft(String(next.otlp.port));
      setMcpDraft(String(next.mcp.port));
    }
  }, []);

  const refresh = useCallback(() => {
    void invoke<PortsStatus>("ports_status")
      .then((next) => applyStatus(next, "poll"))
      .catch(() =>
        setStatus({
          otlp: {
            listening: false,
            port: 0,
            addr: "",
            url: "",
            lastError: "Unable to read ports status",
            busy: false,
          },
          mcp: {
            listening: false,
            port: 0,
            addr: "",
            url: "",
            lastError: "Unable to read ports status",
            busy: false,
          },
          needsClientUpdate: false,
        }),
      );
  }, [applyStatus]);

  useEffect(() => {
    refresh();
    const id = window.setInterval(refresh, 3000);
    return () => window.clearInterval(id);
  }, [refresh]);

  useEffect(() => {
    if (!highlightPorts) return;
    portsSectionRef.current?.scrollIntoView({
      behavior: "smooth",
      block: "nearest",
    });
  }, [highlightPorts]);

  const onCopy = async (key: string, text: string, hint?: string) => {
    const ok = await copyText(text);
    if (ok) {
      setCopied(key);
      setActionHint(hint ?? null);
      setActionError(null);
      window.setTimeout(() => {
        setCopied(null);
        setActionHint(null);
      }, 2200);
    } else {
      setActionError("Could not copy to clipboard.");
    }
  };

  const mcpUrl = status?.mcp.url ?? "";
  const otlpUrl = status?.otlp.url ?? "";
  const cursorLink = mcpUrl ? cursorMcpInstallLinkForUrl(mcpUrl) : "";
  const claudeCmd = mcpUrl ? claudeMcpAddCommand(mcpUrl) : "";
  const codexCmd = mcpUrl ? codexMcpAddCommand(mcpUrl) : "";

  const addToCursor = async () => {
    setActionError(null);
    setActionHint(null);
    if (!cursorLink) return;
    try {
      await openUrl(cursorLink);
      setActionHint("Confirm Install in the Cursor dialog.");
    } catch (err) {
      setActionError(
        `Could not open Cursor (${String(err)}). Use Copy link instead.`,
      );
    }
  };

  const addToClaude = () => {
    setActionError(null);
    if (!claudeCmd) return;
    void onCopy(
      "claude",
      claudeCmd,
      "Copied — paste in a terminal, then restart Claude Code if needed.",
    );
  };

  const addToCodex = () => {
    setActionError(null);
    if (!codexCmd) return;
    void onCopy(
      "codex",
      codexCmd,
      "Copied — paste in a terminal, then restart Codex if needed.",
    );
  };

  const savePorts = async () => {
    setPortsError(null);
    const otlpPort = Number(otlpDraft);
    const mcpPort = Number(mcpDraft);
    if (!Number.isInteger(otlpPort) || !Number.isInteger(mcpPort)) {
      setPortsError("Ports must be integers");
      return;
    }
    setSaving(true);
    try {
      const next = await invoke<PortsStatus>("set_ports", {
        otlpPort,
        mcpPort,
      });
      applyStatus(next, "savePorts");
      onHighlightConsumed?.();
    } catch (err) {
      setPortsError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const findFree = async () => {
    setPortsError(null);
    setSaving(true);
    try {
      const next = await invoke<PortsStatus>("find_free_ports");
      applyStatus(next, "findFree");
      onHighlightConsumed?.();
    } catch (err) {
      setPortsError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const dismissUpdate = async () => {
    try {
      const next = await invoke<PortsStatus>("dismiss_ports_client_update");
      applyStatus(next, "dismiss");
    } catch {
      /* ignore */
    }
  };

  const mcpListening = status?.mcp.listening ?? false;
  const portsDirty =
    status != null &&
    (otlpDraft !== String(status.otlp.port) ||
      mcpDraft !== String(status.mcp.port));
  const portProblem = hasPortProblem(status);
  const showPortRetry = shouldShowPortRetry(status, portsDirty);

  const portsSectionClass = portProblem
    ? "border-b border-danger-border bg-danger-bg px-4 py-3"
    : highlightPorts
      ? "border-b border-ring/40 bg-accent/10 px-4 py-3"
      : "border-b border-border px-4 py-3";

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden">
      <div className="border-b border-border px-4 py-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <p className="text-sm text-muted-foreground">
              Connect your coding agent over local MCP so it can read failed
              traces and suggest fixes.
            </p>
            <button
              type="button"
              onClick={() => setHowOpen((o) => !o)}
              className="mt-1.5 flex items-center gap-1 text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
              aria-expanded={howOpen}
            >
              {howOpen ? (
                <ChevronDown size={12} strokeWidth={1.75} />
              ) : (
                <ChevronRight size={12} strokeWidth={1.75} />
              )}
              How local connections work
            </button>
            {howOpen ? (
              <p className="mt-1.5 max-w-xl text-[11px] leading-relaxed text-muted-foreground">
                Debrix must be running. Cursor opens an install dialog; Claude
                Code and Codex use a one-line terminal command. Optional skills
                plugins add debug/instrument workflows. OTLP ingest is separate
                from MCP — point the SDK at the OTLP URL below.
              </p>
            ) : null}
          </div>
          <span
            className={
              mcpListening
                ? "shrink-0 rounded-full bg-accent/20 px-2.5 py-1 text-xs text-fg"
                : "shrink-0 rounded-full bg-danger-bg px-2.5 py-1 text-xs text-danger-fg"
            }
          >
            MCP {mcpListening ? "listening" : "not listening"}
          </span>
        </div>
      </div>

      {actionError ? (
        <p
          role="alert"
          className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
        >
          {actionError}
        </p>
      ) : null}
      {actionHint ? (
        <p
          aria-live="polite"
          className="border-b border-border bg-surface-hover px-4 py-2 text-sm text-fg"
        >
          {actionHint}
        </p>
      ) : null}
      {portsError ? (
        <p
          role="alert"
          className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
        >
          {portsError}
        </p>
      ) : null}

      <div className="min-h-0 flex-1 overflow-y-auto">
        <section className="border-b border-border px-4 py-3">
          <div className="text-[10px] uppercase tracking-wider text-muted-foreground">
            Connect
          </div>
          <p className="mt-1 text-sm text-muted-foreground">
            Keep Debrix running, then add the MCP server to your host.
          </p>

          <div className="mt-3 grid gap-3 sm:grid-cols-3">
            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Cursor</div>
              <p className="text-xs text-muted-foreground">
                Opens Cursor with Debrix MCP.
              </p>
              <button
                type="button"
                onClick={() => void addToCursor()}
                disabled={!cursorLink}
                className={`mt-auto ${softBtn}`}
              >
                Add to Cursor
              </button>
              <button
                type="button"
                className={softBtnSm}
                onClick={() =>
                  void onCopy("cursor-link", cursorLink, "Install link copied.")
                }
                disabled={!cursorLink}
              >
                {copied === "cursor-link" ? "Copied" : "Copy link"}
              </button>
            </div>

            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Claude Code</div>
              <p className="text-xs text-muted-foreground">
                Copies a <span className="font-mono">claude mcp add</span>{" "}
                command.
              </p>
              <button
                type="button"
                onClick={addToClaude}
                disabled={!claudeCmd}
                className={`mt-auto ${softBtn}`}
              >
                {copied === "claude" ? "Copied" : "Copy install command"}
              </button>
              {claudeCmd ? (
                <pre className="overflow-x-auto rounded border border-border bg-surface px-2 py-1.5 font-mono text-[10px] leading-snug text-muted-foreground">
                  {claudeCmd}
                </pre>
              ) : null}
            </div>

            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Codex</div>
              <p className="text-xs text-muted-foreground">
                Copies a <span className="font-mono">codex mcp add</span>{" "}
                command.
              </p>
              <button
                type="button"
                onClick={addToCodex}
                disabled={!codexCmd}
                className={`mt-auto ${softBtn}`}
              >
                {copied === "codex" ? "Copied" : "Copy install command"}
              </button>
              {codexCmd ? (
                <pre className="overflow-x-auto rounded border border-border bg-surface px-2 py-1.5 font-mono text-[10px] leading-snug text-muted-foreground">
                  {codexCmd}
                </pre>
              ) : null}
            </div>
          </div>

          <p className="mt-3 font-mono text-[11px] text-muted-foreground">
            {mcpUrl || "—"}
          </p>

          <button
            type="button"
            onClick={() => setPluginsOpen((o) => !o)}
            className="mt-3 flex items-center gap-1 text-[11px] text-muted-foreground transition-colors duration-150 hover:text-fg"
            aria-expanded={pluginsOpen}
          >
            {pluginsOpen ? (
              <ChevronDown size={12} strokeWidth={1.75} />
            ) : (
              <ChevronRight size={12} strokeWidth={1.75} />
            )}
            Also install skills (optional)
          </button>
          {pluginsOpen ? (
            <div className="mt-2 space-y-3 rounded border border-border bg-inset px-3 py-3">
              <p className="text-xs text-muted-foreground">
                Optional debrix-plugin skills for debug and instrument
                workflows. MCP tools above work without this.
              </p>
              {(
                [
                  {
                    key: "cursor-plugin",
                    label: "Cursor plugin",
                    snippet: CURSOR_PLUGIN_INSTALL,
                  },
                  {
                    key: "claude-plugin",
                    label: "Claude Code plugin",
                    snippet: CLAUDE_PLUGIN_INSTALL,
                  },
                  {
                    key: "codex-plugin",
                    label: "Codex plugin",
                    snippet: CODEX_PLUGIN_INSTALL,
                  },
                ] as const
              ).map((item) => (
                <div key={item.key} className="flex flex-col gap-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-medium text-fg">
                      {item.label}
                    </span>
                    <button
                      type="button"
                      className={softBtnSm}
                      onClick={() =>
                        void onCopy(
                          item.key,
                          item.snippet,
                          `${item.label} commands copied.`,
                        )
                      }
                    >
                      {copied === item.key ? "Copied" : "Copy"}
                    </button>
                  </div>
                  <pre className="overflow-x-auto rounded border border-border bg-surface px-2 py-1.5 font-mono text-[10px] leading-snug text-muted-foreground">
                    {item.snippet}
                  </pre>
                </div>
              ))}
            </div>
          ) : null}
        </section>

        <section
          id="debrix-ports"
          ref={portsSectionRef}
          className={portsSectionClass}
        >
          <div className="text-[10px] uppercase tracking-wider text-muted-foreground">
            Listen ports
          </div>
          <p className="mt-1 text-sm text-muted-foreground">
            Defaults are uncommon local ports to avoid clashes. If a port is
            busy, free it and retry the binding, or choose different ports —
            then update your app endpoint and reconnect MCP.
          </p>

          <div className="mt-3 flex flex-wrap items-end gap-3">
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              OTLP port
              <input
                type="number"
                min={1024}
                max={65535}
                value={otlpDraft}
                onChange={(e) => setOtlpDraft(e.target.value)}
                className="w-28 rounded border border-border bg-inset px-2 py-1.5 font-mono text-sm text-fg"
              />
            </label>
            <label className="flex flex-col gap-1 text-xs text-muted-foreground">
              MCP port
              <input
                type="number"
                min={1024}
                max={65535}
                value={mcpDraft}
                onChange={(e) => setMcpDraft(e.target.value)}
                className="w-28 rounded border border-border bg-inset px-2 py-1.5 font-mono text-sm text-fg"
              />
            </label>
            <button
              type="button"
              disabled={saving || !portsDirty}
              onClick={() => void savePorts()}
              className={softBtn}
            >
              Save &amp; rebind
            </button>
            {showPortRetry ? (
              <button
                type="button"
                disabled={saving}
                onClick={() => void savePorts()}
                className={`${softBtn} inline-flex items-center gap-1.5`}
              >
                <RefreshCw size={14} aria-hidden />
                Retry binding
              </button>
            ) : null}
            <button
              type="button"
              disabled={saving}
              onClick={() => void findFree()}
              className={softBtn}
            >
              Find free ports
            </button>
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <span className="font-mono text-[11px] text-muted-foreground">
              OTLP <span className="text-fg">{otlpUrl || "—"}</span>
            </span>
            <button
              type="button"
              className={softBtnSm}
              disabled={!otlpUrl}
              onClick={() =>
                void onCopy(
                  "otlp-env-ports",
                  otlpEnvSnippet(otlpUrl),
                  "OTLP env copied.",
                )
              }
            >
              {copied === "otlp-env-ports" ? "Copied" : "Copy OTLP env"}
            </button>
          </div>

          <div className="mt-2 space-y-1 font-mono text-[11px] text-muted-foreground">
            <div>
              OTLP <span className="text-fg">{status?.otlp.url || "—"}</span>
              {status?.otlp.listening
                ? " · listening"
                : status?.otlp.busy
                  ? " · busy"
                  : " · not listening"}
              {status?.otlp.lastError ? (
                <span className="text-danger-fg">
                  {" "}
                  — {status.otlp.lastError}
                </span>
              ) : null}
            </div>
            <div>
              MCP <span className="text-fg">{status?.mcp.url || "—"}</span>
              {status?.mcp.listening
                ? " · listening"
                : status?.mcp.busy
                  ? " · busy"
                  : " · not listening"}
              {status?.mcp.lastError ? (
                <span className="text-danger-fg">
                  {" "}
                  — {status.mcp.lastError}
                </span>
              ) : null}
            </div>
          </div>
        </section>

        {status?.needsClientUpdate ? (
          <section className="border-b border-ring/40 bg-accent/10 px-4 py-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <div className="text-sm font-medium text-fg">
                  Update your app and MCP connection
                </div>
                <p className="mt-1 text-sm text-muted-foreground">
                  Ports changed. Point the SDK at the OTLP URL and reconnect MCP
                  with the buttons above (or paste the snippets below).
                </p>
              </div>
              <button
                type="button"
                onClick={() => void dismissUpdate()}
                className={softBtnSm}
              >
                Dismiss
              </button>
            </div>
            <div className="mt-3 flex flex-col gap-2">
              <pre className="overflow-x-auto rounded border border-border bg-inset px-3 py-2 text-xs text-fg">
                {otlpEnvSnippet(otlpUrl)}
              </pre>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  className={softBtnSm}
                  onClick={() =>
                    void onCopy("otlp-env", otlpEnvSnippet(otlpUrl))
                  }
                >
                  {copied === "otlp-env" ? "Copied" : "Copy OTLP env"}
                </button>
                <button
                  type="button"
                  className={softBtnSm}
                  onClick={() =>
                    void onCopy("otlp-cfg", otlpConfigureSnippet(otlpUrl))
                  }
                >
                  {copied === "otlp-cfg" ? "Copied" : "Copy configure()"}
                </button>
                <button
                  type="button"
                  className={softBtnSm}
                  onClick={() =>
                    void onCopy("mcp-json", mcpConfigJson(mcpUrl, "cursor"))
                  }
                >
                  {copied === "mcp-json" ? "Copied" : "Copy MCP JSON"}
                </button>
              </div>
            </div>
          </section>
        ) : null}

        <section className="px-4 py-3">
          <button
            type="button"
            onClick={() => setManualOpen((o) => !o)}
            className="flex items-center gap-1 text-[10px] uppercase tracking-wider text-muted-foreground transition-colors duration-150 hover:text-fg"
            aria-expanded={manualOpen}
          >
            {manualOpen ? (
              <ChevronDown size={12} strokeWidth={1.75} />
            ) : (
              <ChevronRight size={12} strokeWidth={1.75} />
            )}
            Manual MCP config
          </button>
          {manualOpen ? (
            <div className="mt-2">
              <p className="text-sm text-muted-foreground">
                Fallback if the buttons above are unavailable — paste into your
                host’s MCP settings.
              </p>
              <div className="mt-3 flex flex-wrap gap-2">
                <button
                  type="button"
                  className={softBtnSm}
                  disabled={!mcpUrl}
                  onClick={() =>
                    void onCopy(
                      "cursor-json",
                      mcpConfigJson(mcpUrl, "cursor"),
                      "Cursor JSON copied.",
                    )
                  }
                >
                  {copied === "cursor-json" ? "Copied" : "Copy Cursor JSON"}
                </button>
                <button
                  type="button"
                  className={softBtnSm}
                  disabled={!mcpUrl}
                  onClick={() =>
                    void onCopy(
                      "claude-json",
                      mcpConfigJson(mcpUrl, "claude"),
                      "Claude / Codex JSON copied.",
                    )
                  }
                >
                  {copied === "claude-json"
                    ? "Copied"
                    : "Copy Claude / Codex JSON"}
                </button>
              </div>
              <pre className="mt-3 overflow-x-auto rounded-lg border border-border bg-inset px-3 py-2 text-xs text-fg">
                {mcpUrl ? mcpConfigJson(mcpUrl, "cursor") : "—"}
              </pre>
            </div>
          ) : null}
        </section>
      </div>
    </div>
  );
}
