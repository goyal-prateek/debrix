import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown, ChevronRight } from "lucide-react";
import { formatConversationWhen } from "../lib/time";
import {
  formatBytes,
  type AppSettings,
  type CaptureMessages,
  type MemoryConversation,
  type MemorySummary,
} from "../lib/types";

type MemoryOpResult = {
  processed: number;
  changed: number;
  bytesBefore: number;
  bytesAfter: number;
};

type Pending =
  | { kind: "truncate-agent"; agentName: string }
  | { kind: "delete-agent"; agentName: string }
  | { kind: "truncate-conversation"; traceId: string }
  | {
      kind: "delete-conversation";
      traceId: string;
      deleteTrace: boolean;
    };

const CAPTURE_MODES: {
  mode: CaptureMessages;
  label: string;
  summary: string;
  detail: string;
}[] = [
  {
    mode: "full",
    label: "Full",
    summary: "Complete conversation bodies",
    detail:
      "Stores full messages and responses for Observe, IDE diagnosis, and Failure-to-Eval. Uses the most disk. Applies to the next agent runs only.",
  },
  {
    mode: "preview",
    label: "Preview",
    summary: "Shortened head/tail only",
    detail:
      "Stores truncated previews of messages and responses. Enough to skim in the waterfall; not enough to fully reproduce prompts for IDE or eval. Applies to the next agent runs only.",
  },
  {
    mode: "off",
    label: "Off",
    summary: "No conversation payloads",
    detail:
      "Does not store conversation payloads. Spans, status, and tool I/O are still recorded. Memory stays empty for new runs. Applies to the next agent runs only.",
  },
];

const softBtnMuted =
  "cursor-pointer rounded border border-border px-2.5 py-1.5 text-sm text-muted transition-colors duration-150 hover:border-border-strong hover:text-fg disabled:cursor-not-allowed disabled:opacity-50";
const dangerBtnSm =
  "cursor-pointer rounded border border-danger-border px-2 py-1 text-xs text-danger-fg transition-colors duration-150 hover:bg-danger-bg disabled:cursor-not-allowed disabled:opacity-50";
const warningBtnSm =
  "cursor-pointer rounded border border-warning-border px-2 py-1 text-xs text-warning-fg transition-colors duration-150 hover:bg-warning-bg disabled:cursor-not-allowed disabled:opacity-50";

function formatOpResult(op: string, r: MemoryOpResult): string {
  if (op.startsWith("truncate") && r.changed === 0) {
    return `${op}: nothing to shorten (${r.processed} payload(s) already within limit)`;
  }
  const delta = r.bytesBefore - r.bytesAfter;
  const saved =
    delta > 0
      ? `, saved ${formatBytes(delta)}`
      : delta < 0
        ? `, +${formatBytes(-delta)}`
        : "";
  return `${op}: ${r.changed}/${r.processed} payload(s)${saved}`;
}

export function MemoryPanel() {
  const [summary, setSummary] = useState<MemorySummary | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [conversations, setConversations] = useState<MemoryConversation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [deleteAllOpen, setDeleteAllOpen] = useState(false);
  const [howOpen, setHowOpen] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const [mem, appSettings] = await Promise.all([
        invoke<MemorySummary>("memory_summary"),
        invoke<AppSettings>("get_app_settings"),
      ]);
      setSummary(mem);
      setSettings(appSettings);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const loadConversations = useCallback(async (agentName: string) => {
    try {
      const rows = await invoke<MemoryConversation[]>("memory_conversations", {
        agentName,
      });
      setConversations(rows);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (
      selectedAgent &&
      summary &&
      !summary.agents.some((a) => a.agentName === selectedAgent)
    ) {
      setSelectedAgent(null);
    }
  }, [selectedAgent, summary]);

  useEffect(() => {
    if (selectedAgent) {
      void loadConversations(selectedAgent);
    } else {
      setConversations([]);
    }
  }, [selectedAgent, loadConversations]);

  const setCapture = async (mode: CaptureMessages) => {
    setBusy(true);
    try {
      const next = await invoke<AppSettings>("set_capture_messages", { mode });
      setSettings(next);
      setStatus(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const run = async (
    fn: () => Promise<MemoryOpResult | void>,
    opts?: { reloadAgent?: string | null; statusLabel?: string },
  ) => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const result = await fn();
      await refresh();
      const reload =
        opts?.reloadAgent === undefined ? selectedAgent : opts.reloadAgent;
      if (reload) await loadConversations(reload);
      if (result && opts?.statusLabel) {
        setStatus(formatOpResult(opts.statusLabel, result));
      } else if (opts?.statusLabel) {
        setStatus(opts.statusLabel);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
      setPending(null);
      setDeleteAllOpen(false);
    }
  };

  const confirmPending = () => {
    if (!pending) return;
    const p = pending;
    if (p.kind === "truncate-agent") {
      void run(
        () =>
          invoke<MemoryOpResult>("truncate_agent", {
            agentName: p.agentName,
          }),
        { statusLabel: `Truncate agent "${p.agentName}"` },
      );
      return;
    }
    if (p.kind === "delete-agent") {
      void run(
        async () => {
          const result = await invoke<MemoryOpResult>("delete_agent_data", {
            agentName: p.agentName,
          });
          setSelectedAgent(null);
          return result;
        },
        {
          reloadAgent: null,
          statusLabel: `Delete agent "${p.agentName}"`,
        },
      );
      return;
    }
    if (p.kind === "truncate-conversation") {
      void run(
        () =>
          invoke<MemoryOpResult>("truncate_conversation", {
            traceId: p.traceId,
          }),
        { statusLabel: "Truncate conversation" },
      );
      return;
    }
    void run(
      () =>
        invoke<MemoryOpResult>("delete_conversation_payloads", {
          traceId: p.traceId,
          deleteTrace: p.deleteTrace,
        }),
      { statusLabel: "Delete conversation" },
    );
  };

  const confirmDeleteAll = () => {
    void run(
      async () => {
        const result = await invoke<MemoryOpResult>("delete_all_data");
        setSelectedAgent(null);
        return result;
      },
      { reloadAgent: null, statusLabel: "Delete everything" },
    );
  };

  const pendingCopy = (() => {
    if (!pending) return null;
    if (pending.kind === "truncate-agent") {
      return {
        title: `Truncate agent “${pending.agentName}”?`,
        body: "Not recursive — only this agent’s payloads. Contents are shortened and marked [TRUNCATED by Debrix]. IDE / Failure-to-Eval may be incomplete afterward.",
        confirm: "Truncate",
        danger: false as boolean,
        toggleTrace: false as boolean,
      };
    }
    if (pending.kind === "delete-agent") {
      return {
        title: `Delete agent “${pending.agentName}”?`,
        body: "Removes payloads and traces for this agent. This cannot be undone.",
        confirm: "Delete",
        danger: true,
        toggleTrace: false,
      };
    }
    if (pending.kind === "truncate-conversation") {
      return {
        title: "Truncate conversation?",
        body: "Message contents will be shortened and marked [TRUNCATED by Debrix].",
        confirm: "Truncate",
        danger: false,
        toggleTrace: false,
      };
    }
    return {
      title: "Delete conversation payloads?",
      body: pending.deleteTrace
        ? "Payloads and the trace skeleton (spans) will be removed."
        : "Payloads will be removed; the span tree is kept.",
      confirm: "Delete",
      danger: true,
      toggleTrace: true,
    };
  })();

  const activeCapture =
    CAPTURE_MODES.find((m) => m.mode === settings?.captureMessages) ??
    CAPTURE_MODES[0];
  const captureOff = settings?.captureMessages === "off";
  const agentCount = summary?.agents.length ?? 0;

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <div className="border-b border-border px-4 py-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <p className="text-sm text-muted">
              Manage conversation payloads stored for Observe, IDE diagnosis,
              and Failure-to-Eval.
            </p>
            <button
              type="button"
              onClick={() => setHowOpen((o) => !o)}
              className="mt-1.5 flex items-center gap-1 text-[11px] text-muted transition-colors duration-150 hover:text-fg"
              aria-expanded={howOpen}
            >
              {howOpen ? (
                <ChevronDown size={12} strokeWidth={1.75} />
              ) : (
                <ChevronRight size={12} strokeWidth={1.75} />
              )}
              How Memory works
            </button>
            {howOpen ? (
              <p className="mt-1.5 max-w-xl text-[11px] leading-relaxed text-muted">
                Conversation message/response blobs live here. Spans, status,
                and tool I/O are recorded separately; Replay is not managed on
                this page. Capture policy applies to the next agent runs only
                and does not rewrite existing data. Env{" "}
                <code className="text-fg">DEBRIX_CAPTURE_MESSAGES</code>{" "}
                overrides the UI when set.
              </p>
            ) : null}
          </div>
          <div className="flex shrink-0 flex-col items-end gap-2">
            <span
              className={
                captureOff
                  ? "rounded-full bg-danger-bg px-2.5 py-1 text-xs text-danger-fg"
                  : "rounded-full bg-accent/20 px-2.5 py-1 text-xs text-fg"
              }
            >
              Capture: {activeCapture.label}
            </span>
          </div>
        </div>
      </div>

      {error ? (
        <p
          role="alert"
          className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
        >
          {error}
        </p>
      ) : null}
      {status ? (
        <p
          aria-live="polite"
          className="border-b border-border bg-surface-hover px-4 py-2 text-sm text-fg"
        >
          {status}
        </p>
      ) : null}

      {pendingCopy ? (
        <div
          role="status"
          className="border-b border-warning-border bg-warning-bg px-4 py-3"
        >
          <p className="text-sm font-medium text-fg">{pendingCopy.title}</p>
          <p className="mt-1 text-xs text-muted">{pendingCopy.body}</p>
          {pendingCopy.toggleTrace &&
          pending?.kind === "delete-conversation" ? (
            <label className="mt-2 flex items-center gap-2 text-xs text-fg">
              <input
                type="checkbox"
                checked={pending.deleteTrace}
                onChange={(e) =>
                  setPending({
                    ...pending,
                    deleteTrace: e.target.checked,
                  })
                }
              />
              Also delete trace skeleton (spans)
            </label>
          ) : null}
          <div className="mt-2 flex gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={confirmPending}
              className={
                pendingCopy.danger
                  ? "cursor-pointer rounded border border-danger-border bg-danger-bg px-2.5 py-1 text-xs text-danger-fg transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-50"
                  : "cursor-pointer rounded border border-warning-border bg-warning-bg px-2.5 py-1 text-xs text-warning-fg transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-50"
              }
            >
              {pendingCopy.confirm}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setPending(null)}
              className="cursor-pointer rounded border border-border-strong px-2.5 py-1 text-xs text-muted transition-colors duration-150 hover:text-fg disabled:cursor-not-allowed disabled:opacity-50"
            >
              Cancel
            </button>
          </div>
        </div>
      ) : null}

      <div className="border-b border-border px-4 py-2.5">
        <div className="flex flex-wrap items-end justify-between gap-2">
          <div className="min-w-0">
            <p className="text-[10px] uppercase tracking-wider text-muted">
              Capture policy
            </p>
            <p className="mt-0.5 text-xs text-muted">
              What new runs store as conversation payloads.
            </p>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {CAPTURE_MODES.map((m) => (
              <button
                key={m.mode}
                type="button"
                disabled={busy}
                onClick={() => void setCapture(m.mode)}
                className={
                  settings?.captureMessages === m.mode
                    ? "cursor-pointer rounded border border-accent bg-accent/15 px-2.5 py-1.5 text-left text-sm text-fg transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-50"
                    : "cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-left text-sm text-muted transition-colors duration-150 hover:border-border-hover hover:text-fg disabled:cursor-not-allowed disabled:opacity-50"
                }
              >
                <span className="block font-medium">{m.label}</span>
                <span className="mt-0.5 block text-[11px] opacity-80">
                  {m.summary}
                </span>
              </button>
            ))}
          </div>
        </div>
        <div className="mt-2 rounded border border-border bg-inset px-3 py-2">
          <p className="text-[10px] uppercase tracking-wider text-muted">
            Selected — {activeCapture.label}
          </p>
          <p className="mt-1 text-xs leading-relaxed text-fg">
            {activeCapture.detail}
          </p>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border px-4 py-2">
        <span className="text-xs text-muted">
          On disk{" "}
          <strong className="text-fg">
            {formatBytes(summary?.payloadsDiskBytes ?? 0)}
          </strong>
          {" · "}
          uncompressed{" "}
          <strong className="text-fg">
            {formatBytes(summary?.totalPayloadBytes ?? 0)}
          </strong>{" "}
          ({summary?.totalPayloadCount ?? 0} files) · SQLite{" "}
          <strong className="text-fg">
            {formatBytes(summary?.dbBytes ?? 0)}
          </strong>
          {settings ? (
            <>
              {" "}
              · truncate ≤{" "}
              <strong className="text-fg">
                {settings.truncateCharsPerMessage}
              </strong>{" "}
              chars
            </>
          ) : null}
        </span>
        <button
          type="button"
          disabled={busy}
          onClick={() => setDeleteAllOpen(true)}
          className="ml-auto cursor-pointer rounded border border-danger-border px-2 py-0.5 text-xs text-danger-fg transition-colors duration-150 hover:bg-danger-bg disabled:cursor-not-allowed disabled:opacity-50"
        >
          Delete everything
        </button>
      </div>

      <div className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(240px,280px)_minmax(0,1fr)]">
        <aside className="flex min-h-0 min-w-0 flex-col border-r border-border bg-panel">
          <div className="flex items-center justify-between border-b border-border px-3 py-1.5">
            <h3 className="text-[10px] uppercase tracking-wider text-muted">
              Agents
            </h3>
            <span className="text-[10px] text-muted">{agentCount}</span>
          </div>
          {agentCount === 0 ? (
            <div className="px-3 py-8 text-center">
              {captureOff ? (
                <>
                  <p className="text-sm text-muted">
                    Capture is Off — new runs won’t store conversation payloads.
                  </p>
                  <p className="mt-1 text-xs text-muted">
                    Spans, status, and tool I/O are still recorded. Switch
                    Capture to Full or Preview above to collect payloads.
                  </p>
                </>
              ) : (
                <>
                  <p className="text-sm text-muted">
                    No payload data yet — run an instrumented agent.
                  </p>
                  <p className="mt-1 text-xs text-muted">
                    New runs with Capture {activeCapture.label} will appear here.
                  </p>
                </>
              )}
            </div>
          ) : (
            <ul className="min-h-0 flex-1 overflow-auto">
              {summary!.agents.map((a) => {
                const selected = selectedAgent === a.agentName;
                return (
                  <li key={a.agentName}>
                    <button
                      type="button"
                      onClick={() => setSelectedAgent(a.agentName)}
                      aria-current={selected ? "true" : undefined}
                      className={
                        selected
                          ? "w-full cursor-pointer border-l-2 border-accent bg-surface-active px-3 py-2.5 text-left transition-colors duration-150"
                          : "w-full cursor-pointer border-l-2 border-transparent px-3 py-2.5 text-left transition-colors duration-150 hover:bg-surface-hover"
                      }
                    >
                      <span className="block truncate text-sm font-medium text-fg">
                        {a.agentName}
                      </span>
                      <span className="mt-0.5 block text-[11px] text-muted">
                        {formatBytes(a.payloadBytes)} · {a.conversationCount}{" "}
                        conversations
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </aside>

        <section className="flex min-h-0 min-w-0 flex-col">
          {!selectedAgent ? (
            <div className="flex h-full flex-col items-center justify-center gap-1 px-6 text-center">
              <p className="text-sm text-muted">
                Select an agent to view conversations
              </p>
              <p className="max-w-sm text-xs text-muted">
                Truncate or delete payloads per agent or conversation from this
                panel.
              </p>
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-2">
                <div className="min-w-0">
                  <h3 className="text-[10px] uppercase tracking-wider text-muted">
                    Conversations
                  </h3>
                  <p className="truncate text-sm text-fg">{selectedAgent}</p>
                </div>
                <div className="flex shrink-0 gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      setPending({
                        kind: "truncate-agent",
                        agentName: selectedAgent,
                      })
                    }
                    className={warningBtnSm}
                  >
                    Truncate agent
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      setPending({
                        kind: "delete-agent",
                        agentName: selectedAgent,
                      })
                    }
                    className={dangerBtnSm}
                  >
                    Delete agent
                  </button>
                </div>
              </div>
              <div className="min-h-0 flex-1 overflow-auto">
                {conversations.length === 0 ? (
                  <div className="px-3 py-8 text-center">
                    <p className="text-sm text-muted">
                      No conversations with payloads for this agent
                    </p>
                    <p className="mt-1 text-xs text-muted">
                      Payloads may have been removed, or were never captured.
                    </p>
                  </div>
                ) : (
                  <ul>
                    {conversations.map((c) => (
                      <li
                        key={c.traceId}
                        className="border-b border-border/50 px-3 py-2.5"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                              <p className="truncate text-sm text-fg">
                                {c.title ?? "trace"}
                              </p>
                              {c.hasError ? (
                                <span className="text-[11px] text-danger-fg">
                                  error
                                </span>
                              ) : null}
                            </div>
                            <p className="mt-0.5 text-[11px] text-muted">
                              <span className="text-fg/80">
                                {formatConversationWhen(c.startedAtNs)}
                              </span>
                              <span className="mx-1.5 text-border-strong">
                                ·
                              </span>
                              <span className="font-mono">
                                {c.traceId.slice(0, 16)}…
                              </span>
                              <span className="mx-1.5 text-border-strong">
                                ·
                              </span>
                              {formatBytes(c.payloadBytes)} · {c.payloadCount}{" "}
                              payload(s)
                            </p>
                          </div>
                          <div className="flex shrink-0 gap-1.5">
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() =>
                                setPending({
                                  kind: "truncate-conversation",
                                  traceId: c.traceId,
                                })
                              }
                              className={warningBtnSm}
                            >
                              Truncate
                            </button>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() =>
                                setPending({
                                  kind: "delete-conversation",
                                  traceId: c.traceId,
                                  deleteTrace: false,
                                })
                              }
                              className={dangerBtnSm}
                            >
                              Delete
                            </button>
                          </div>
                        </div>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            </>
          )}
        </section>
      </div>

      {deleteAllOpen ? (
        <div
          className="absolute inset-0 z-20 flex items-center justify-center bg-overlay px-4"
          role="presentation"
          onClick={() => !busy && setDeleteAllOpen(false)}
          onKeyDown={(e) => {
            if (e.key === "Escape" && !busy) setDeleteAllOpen(false);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="delete-all-title"
            className="w-full max-w-md rounded-lg border border-danger-border bg-bg p-5 shadow-xl"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}
          >
            <h3
              id="delete-all-title"
              className="text-base font-semibold text-fg"
            >
              Delete everything?
            </h3>
            <p className="mt-2 text-sm leading-relaxed text-muted">
              Permanently removes all traces and conversation payloads from this
              machine. Capture policy settings are kept. This cannot be undone.
            </p>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => setDeleteAllOpen(false)}
                className={softBtnMuted}
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={confirmDeleteAll}
                className="cursor-pointer rounded border border-danger-border bg-danger-bg px-3 py-1.5 text-sm text-danger-fg transition-colors duration-150 hover:bg-danger-bg disabled:cursor-not-allowed disabled:opacity-50"
              >
                Delete everything
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
