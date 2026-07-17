import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  claudeMcpAddCommand,
  codexMcpAddCommand,
  cursorMcpInstallLinkForUrl,
} from "../lib/mcpInstall";
import {
  mcpConfigJson,
  otlpConfigureSnippet,
  otlpEnvSnippet,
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
};

export function IdeConnectionPanel({ highlightPorts = false }: Props) {
  const [status, setStatus] = useState<PortsStatus | null>(null);
  const [otlpDraft, setOtlpDraft] = useState("");
  const [mcpDraft, setMcpDraft] = useState("");
  const [copied, setCopied] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionHint, setActionHint] = useState<string | null>(null);
  const [portsError, setPortsError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const draftRef = useRef({ otlp: "", mcp: "" });
  draftRef.current = { otlp: otlpDraft, mcp: mcpDraft };

  const applyStatus = useCallback(
    (next: PortsStatus, source: string) => {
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
    },
    [],
  );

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

  const onCopy = async (key: string, text: string, hint?: string) => {
    const ok = await copyText(text);
    if (ok) {
      setCopied(key);
      setActionHint(hint ?? null);
      window.setTimeout(() => {
        setCopied(null);
        setActionHint(null);
      }, 2200);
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
        `Could not open Cursor (${String(err)}). Use Copy command instead.`,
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
      const next = await invoke<PortsStatus>("set_ports", { otlpPort, mcpPort });
      applyStatus(next, "savePorts");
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
  const portProblem = Boolean(
    status?.otlp.busy ||
      status?.mcp.busy ||
      status?.otlp.lastError ||
      status?.mcp.lastError,
  );
  const portsDirty =
    status != null &&
    (otlpDraft !== String(status.otlp.port) ||
      mcpDraft !== String(status.mcp.port));

  const softBtn =
    "cursor-pointer rounded border border-border-strong px-3 py-2 text-sm text-fg transition-colors hover:border-accent disabled:cursor-not-allowed disabled:opacity-40";
  const softBtnSm =
    "cursor-pointer rounded border border-border px-2.5 py-1.5 text-xs text-muted transition-colors hover:border-border-hover hover:text-fg disabled:cursor-not-allowed disabled:opacity-40";

  return (
    <div className="h-full overflow-auto px-6 py-5">
      <div className="mx-auto flex max-w-2xl flex-col gap-6">
        <header className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 className="text-base font-semibold text-fg">IDE connection</h2>
            <p className="mt-1 text-sm text-muted">
              Connect your coding agent to Debrix over local MCP so it can read
              failed traces and suggest fixes.
            </p>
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
        </header>

        <section className="rounded-lg border border-border bg-panel px-4 py-4">
          <div className="text-[10px] uppercase tracking-wider text-muted">
            Connect
          </div>
          <p className="mt-1 text-sm text-muted">
            Keep Debrix running. Cursor opens an install dialog; Claude Code and
            Codex use a one-line terminal command.
          </p>

          <div className="mt-4 grid gap-3 sm:grid-cols-3">
            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Cursor</div>
              <p className="text-xs text-muted">Opens Cursor with Debrix MCP.</p>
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
                  onCopy("cursor-link", cursorLink, "Install link copied.")
                }
                disabled={!cursorLink}
              >
                {copied === "cursor-link" ? "Copied" : "Copy link"}
              </button>
            </div>

            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Claude Code</div>
              <p className="text-xs text-muted">
                Copies a <span className="font-mono">claude mcp add</span>{" "}
                command.
              </p>
              <button
                type="button"
                onClick={addToClaude}
                disabled={!claudeCmd}
                className={`mt-auto ${softBtn}`}
              >
                {copied === "claude" ? "Copied" : "Add to Claude Code"}
              </button>
              <button
                type="button"
                className={softBtnSm}
                onClick={() =>
                  onCopy("claude-cmd", claudeCmd, "Command copied.")
                }
                disabled={!claudeCmd}
              >
                {copied === "claude-cmd" ? "Copied" : "Copy command"}
              </button>
            </div>

            <div className="flex flex-col gap-2 rounded-lg border border-border bg-inset px-3 py-3">
              <div className="text-sm font-medium text-fg">Codex</div>
              <p className="text-xs text-muted">
                Copies a <span className="font-mono">codex mcp add</span>{" "}
                command.
              </p>
              <button
                type="button"
                onClick={addToCodex}
                disabled={!codexCmd}
                className={`mt-auto ${softBtn}`}
              >
                {copied === "codex" ? "Copied" : "Add to Codex"}
              </button>
              <button
                type="button"
                className={softBtnSm}
                onClick={() => onCopy("codex-cmd", codexCmd, "Command copied.")}
                disabled={!codexCmd}
              >
                {copied === "codex-cmd" ? "Copied" : "Copy command"}
              </button>
            </div>
          </div>

          {actionHint ? (
            <p className="mt-3 text-xs text-fg">{actionHint}</p>
          ) : null}
          {actionError ? (
            <p className="mt-3 text-xs text-danger-fg">{actionError}</p>
          ) : null}
          <p className="mt-3 font-mono text-[11px] text-muted">{mcpUrl || "—"}</p>
        </section>

        <section
          id="debrix-ports"
          className={
            highlightPorts || portProblem
              ? "rounded-lg border border-danger-fg/40 bg-danger-bg px-4 py-4"
              : "rounded-lg border border-border bg-panel px-4 py-4"
          }
        >
          <div className="text-[10px] uppercase tracking-wider text-muted">
            Listen ports
          </div>
          <p className="mt-1 text-sm text-muted">
            Defaults are uncommon local ports to avoid clashes. If a port is
            busy, change it or find free ones — then update your app endpoint
            and reconnect MCP.
          </p>

          <div className="mt-3 flex flex-wrap items-end gap-3">
            <label className="flex flex-col gap-1 text-xs text-muted">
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
            <label className="flex flex-col gap-1 text-xs text-muted">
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
            <button
              type="button"
              disabled={saving}
              onClick={() => void findFree()}
              className={softBtn}
            >
              Find free ports
            </button>
          </div>

          <div className="mt-3 space-y-1 font-mono text-[11px] text-muted">
            <div>
              OTLP{" "}
              <span className="text-fg">{status?.otlp.url || "—"}</span>
              {status?.otlp.listening
                ? " · listening"
                : status?.otlp.busy
                  ? " · busy"
                  : " · not listening"}
              {status?.otlp.lastError ? (
                <span className="text-danger-fg"> — {status.otlp.lastError}</span>
              ) : null}
            </div>
            <div>
              MCP{" "}
              <span className="text-fg">{status?.mcp.url || "—"}</span>
              {status?.mcp.listening
                ? " · listening"
                : status?.mcp.busy
                  ? " · busy"
                  : " · not listening"}
              {status?.mcp.lastError ? (
                <span className="text-danger-fg"> — {status.mcp.lastError}</span>
              ) : null}
            </div>
          </div>
          {portsError ? (
            <p className="mt-2 text-xs text-danger-fg">{portsError}</p>
          ) : null}
        </section>

        {status?.needsClientUpdate ? (
          <section className="rounded-lg border border-accent/40 bg-accent/10 px-4 py-4">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <div className="text-sm font-medium text-fg">
                  Update your app and MCP connection
                </div>
                <p className="mt-1 text-sm text-muted">
                  Ports changed. Point the SDK at the OTLP URL and reconnect MCP
                  with the buttons above (or paste the snippets below).
                </p>
              </div>
              <button
                type="button"
                onClick={() => void dismissUpdate()}
                className="shrink-0 rounded border border-border px-2 py-1 text-xs text-muted hover:text-fg"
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
                  className="rounded border border-border px-2.5 py-1 text-xs text-muted hover:text-fg"
                  onClick={() => onCopy("otlp-env", otlpEnvSnippet(otlpUrl))}
                >
                  {copied === "otlp-env" ? "Copied" : "Copy OTLP env"}
                </button>
                <button
                  type="button"
                  className="rounded border border-border px-2.5 py-1 text-xs text-muted hover:text-fg"
                  onClick={() =>
                    onCopy("otlp-cfg", otlpConfigureSnippet(otlpUrl))
                  }
                >
                  {copied === "otlp-cfg" ? "Copied" : "Copy configure()"}
                </button>
                <button
                  type="button"
                  className="rounded border border-border px-2.5 py-1 text-xs text-muted hover:text-fg"
                  onClick={() =>
                    onCopy("mcp-json", mcpConfigJson(mcpUrl, "cursor"))
                  }
                >
                  {copied === "mcp-json" ? "Copied" : "Copy MCP JSON"}
                </button>
              </div>
            </div>
          </section>
        ) : null}

        <section className="rounded-lg border border-border bg-panel px-4 py-4">
          <div className="text-[10px] uppercase tracking-wider text-muted">
            Manual MCP config
          </div>
          <p className="mt-1 text-sm text-muted">
            Fallback if the buttons above are unavailable — paste into your
            host’s MCP settings.
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <button
              type="button"
              className="rounded border border-border px-2.5 py-1 text-xs text-muted hover:border-border-hover hover:text-fg"
              disabled={!mcpUrl}
              onClick={() => onCopy("cursor-json", mcpConfigJson(mcpUrl, "cursor"))}
            >
              {copied === "cursor-json" ? "Copied" : "Copy Cursor JSON"}
            </button>
            <button
              type="button"
              className="rounded border border-border px-2.5 py-1 text-xs text-muted hover:border-border-hover hover:text-fg"
              disabled={!mcpUrl}
              onClick={() => onCopy("claude-json", mcpConfigJson(mcpUrl, "claude"))}
            >
              {copied === "claude-json" ? "Copied" : "Copy Claude / Codex JSON"}
            </button>
          </div>
          <pre className="mt-3 overflow-x-auto rounded-lg border border-border bg-inset px-3 py-2 text-xs text-fg">
            {mcpUrl ? mcpConfigJson(mcpUrl, "cursor") : "—"}
          </pre>
        </section>
      </div>
    </div>
  );
}
