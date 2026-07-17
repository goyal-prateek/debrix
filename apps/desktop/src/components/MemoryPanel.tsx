import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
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

type Props = {
  onClose?: () => void;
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

export function MemoryPanel({ onClose }: Props) {
  const [summary, setSummary] = useState<MemorySummary | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [conversations, setConversations] = useState<MemoryConversation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [deleteAllOpen, setDeleteAllOpen] = useState(false);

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

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <div className="flex items-start justify-between gap-3 border-b border-white/10 px-4 py-3">
        <div>
          <p className="text-[10px] tracking-[0.18em] text-[var(--muted)] uppercase">
            Storage
          </p>
          <h2 className="text-lg font-semibold text-[var(--fg)]">Memory</h2>
          <p className="mt-1 max-w-xl text-xs text-[var(--muted)]">
            Conversation payloads for Observe / IDE / Failure-to-Eval. Replay
            uses tool I/O separately and is not managed here.
          </p>
        </div>
        <div className="flex gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void refresh()}
            className="rounded border border-white/20 px-2.5 py-1.5 text-sm text-[var(--fg)] hover:border-[var(--accent)]"
          >
            Refresh
          </button>
          {onClose ? (
            <button
              type="button"
              onClick={onClose}
              className="rounded border border-white/20 px-2.5 py-1.5 text-sm text-[var(--muted)]"
            >
              Close
            </button>
          ) : null}
        </div>
      </div>

      {error ? (
        <p className="border-b border-red-500/30 bg-red-950/40 px-4 py-2 text-sm text-red-200">
          {error}
        </p>
      ) : null}
      {status ? (
        <p className="border-b border-white/10 bg-white/5 px-4 py-2 text-sm text-[var(--fg)]">
          {status}
        </p>
      ) : null}

      {pendingCopy ? (
        <div className="border-b border-amber-500/30 bg-amber-950/30 px-4 py-3">
          <p className="text-sm font-medium text-[var(--fg)]">
            {pendingCopy.title}
          </p>
          <p className="mt-1 text-xs text-[var(--muted)]">{pendingCopy.body}</p>
          {pendingCopy.toggleTrace &&
          pending?.kind === "delete-conversation" ? (
            <label className="mt-2 flex items-center gap-2 text-xs text-[var(--fg)]">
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
                  ? "rounded border border-red-500/50 bg-red-950/50 px-2.5 py-1 text-xs text-red-100"
                  : "rounded border border-amber-500/50 bg-amber-950/40 px-2.5 py-1 text-xs text-amber-100"
              }
            >
              {pendingCopy.confirm}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setPending(null)}
              className="rounded border border-white/20 px-2.5 py-1 text-xs text-[var(--muted)]"
            >
              Cancel
            </button>
          </div>
        </div>
      ) : null}

      <div className="border-b border-white/10 px-4 py-3">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <p className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
              Capture policy
            </p>
            <p className="mt-0.5 text-xs text-[var(--muted)]">
              What new runs store as conversation payloads. Does not rewrite
              existing data. Env{" "}
              <code className="text-[var(--fg)]">DEBRIX_CAPTURE_MESSAGES</code>{" "}
              overrides this when set.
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
                    ? "rounded border border-[var(--accent)] bg-[var(--accent)]/15 px-3 py-1.5 text-left text-sm text-[var(--fg)]"
                    : "rounded border border-white/20 px-3 py-1.5 text-left text-sm text-[var(--muted)] hover:border-white/35 hover:text-[var(--fg)]"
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
        <div className="mt-3 rounded border border-white/10 bg-black/20 px-3 py-2.5">
          <p className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
            Selected — {activeCapture.label}
          </p>
          <p className="mt-1 text-sm leading-relaxed text-[var(--fg)]">
            {activeCapture.detail}
          </p>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-white/10 px-4 py-2.5">
        <span className="text-xs text-[var(--muted)]">
          On disk{" "}
          <strong className="text-[var(--fg)]">
            {formatBytes(summary?.payloadsDiskBytes ?? 0)}
          </strong>
          {" · "}
          uncompressed{" "}
          <strong className="text-[var(--fg)]">
            {formatBytes(summary?.totalPayloadBytes ?? 0)}
          </strong>{" "}
          ({summary?.totalPayloadCount ?? 0} files) · SQLite{" "}
          <strong className="text-[var(--fg)]">
            {formatBytes(summary?.dbBytes ?? 0)}
          </strong>
          {settings ? (
            <>
              {" "}
              · truncate ≤{" "}
              <strong className="text-[var(--fg)]">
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
          className="ml-auto rounded border border-red-500/40 px-2 py-0.5 text-xs text-red-200 hover:bg-red-950/40"
        >
          Delete everything
        </button>
      </div>

      <div
        className="flex min-h-0 flex-1"
        style={{
          display: "grid",
          gridTemplateColumns: "280px minmax(0,1fr)",
        }}
      >
        <aside className="flex min-h-0 min-w-0 flex-col border-r border-white/10 bg-black/15">
          <div className="flex items-center justify-between border-b border-white/10 px-3 py-1.5">
            <h3 className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
              Agents
            </h3>
            <span className="text-[10px] text-[var(--muted)]">
              {summary?.agents.length ?? 0}
            </span>
          </div>
          {(summary?.agents.length ?? 0) === 0 ? (
            <div className="px-3 py-8 text-center text-sm text-[var(--muted)]">
              No payload data yet.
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
                      className={
                        selected
                          ? "w-full border-l-2 border-[var(--accent)] bg-white/8 px-3 py-2.5 text-left"
                          : "w-full border-l-2 border-transparent px-3 py-2.5 text-left hover:bg-white/5"
                      }
                    >
                      <span className="block truncate text-sm font-medium text-[var(--fg)]">
                        {a.agentName}
                      </span>
                      <span className="mt-0.5 block text-[11px] text-[var(--muted)]">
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
              <p className="text-sm text-[var(--muted)]">
                Select an agent to view conversations
              </p>
              <p className="max-w-sm text-xs text-[var(--muted)]/70">
                Truncate or delete payloads per agent or conversation from this
                panel.
              </p>
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2 border-b border-white/10 px-3 py-2">
                <div className="min-w-0">
                  <h3 className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Conversations
                  </h3>
                  <p className="truncate text-sm text-[var(--fg)]">
                    {selectedAgent}
                  </p>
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
                    className="rounded border border-amber-500/40 px-2 py-1 text-xs text-amber-100"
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
                    className="rounded border border-red-500/40 px-2 py-1 text-xs text-red-200"
                  >
                    Delete agent
                  </button>
                </div>
              </div>
              <div className="min-h-0 flex-1 overflow-auto">
                {conversations.length === 0 ? (
                  <div className="px-3 py-8 text-center text-sm text-[var(--muted)]">
                    No conversations with payloads.
                  </div>
                ) : (
                  <ul>
                    {conversations.map((c) => (
                      <li
                        key={c.traceId}
                        className="border-b border-white/5 px-3 py-2.5"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                              <p className="truncate text-sm text-[var(--fg)]">
                                {c.title ?? "trace"}
                              </p>
                              {c.hasError ? (
                                <span className="text-[11px] text-red-300">
                                  error
                                </span>
                              ) : null}
                            </div>
                            <p className="mt-0.5 text-[11px] text-[var(--muted)]">
                              <span className="text-[var(--fg)]/80">
                                {formatConversationWhen(c.startedAtNs)}
                              </span>
                              <span className="mx-1.5 text-white/20">·</span>
                              <span className="font-mono">
                                {c.traceId.slice(0, 16)}…
                              </span>
                              <span className="mx-1.5 text-white/20">·</span>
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
                              className="rounded border border-amber-500/40 px-2 py-1 text-[11px] text-amber-100"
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
                              className="rounded border border-red-500/40 px-2 py-1 text-[11px] text-red-200"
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
          className="absolute inset-0 z-20 flex items-center justify-center bg-black/60 px-4"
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
            className="w-full max-w-md rounded-lg border border-red-500/40 bg-[var(--bg)] p-5 shadow-xl"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}
          >
            <h3
              id="delete-all-title"
              className="text-base font-semibold text-[var(--fg)]"
            >
              Delete everything?
            </h3>
            <p className="mt-2 text-sm leading-relaxed text-[var(--muted)]">
              Permanently removes all traces and conversation payloads from this
              machine. Capture policy settings are kept. This cannot be undone.
            </p>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => setDeleteAllOpen(false)}
                className="rounded border border-white/20 px-3 py-1.5 text-sm text-[var(--muted)] hover:text-[var(--fg)]"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={confirmDeleteAll}
                className="rounded border border-red-500/50 bg-red-950/60 px-3 py-1.5 text-sm text-red-100 hover:bg-red-950/80"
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
