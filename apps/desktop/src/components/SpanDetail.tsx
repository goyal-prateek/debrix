import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy } from "lucide-react";
import { formatDurationNs } from "../lib/time";
import {
  STATUS_ERROR,
  formatBytes,
  type SpanDetail as SpanDetailData,
} from "../lib/types";

export type AddMockFromSpan = {
  kind: "tool" | "mcp";
  name: string;
  server?: string;
  matchArgsText?: string;
  resultText?: string;
};

type Props = {
  detail: SpanDetailData | null;
  loading: boolean;
  onClose: () => void;
  onAddMock?: (prefill: AddMockFromSpan) => void;
};

const PRETTY_KEYS = new Set([
  "debrix.messages",
  "debrix.messages.preview",
  "debrix.response",
  "debrix.response.preview",
]);

function prettyValue(key: string, value: string): string {
  if (!PRETTY_KEYS.has(key) && !key.endsWith(".preview")) return value;
  try {
    return JSON.stringify(JSON.parse(value), null, 2);
  } catch {
    return value;
  }
}

function statusLabel(code: number): string {
  if (code === STATUS_ERROR) return "ERROR";
  if (code === 1) return "OK";
  return "UNSET";
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    /* ignore */
  }
}

function attr(
  attributes: { key: string; value: string }[],
  key: string,
): string | undefined {
  return attributes.find((a) => a.key === key)?.value;
}

function Pill({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  const [hovering, setHovering] = useState(false);
  const [copied, setCopied] = useState(false);
  const copiedTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (copiedTimer.current) clearTimeout(copiedTimer.current);
    };
  }, []);

  return (
    <button
      type="button"
      title={copied ? "Copied" : `Copy ${label}`}
      onMouseEnter={() => setHovering(true)}
      onMouseLeave={() => {
        setHovering(false);
        setCopied(false);
        if (copiedTimer.current) {
          clearTimeout(copiedTimer.current);
          copiedTimer.current = null;
        }
      }}
      onClick={() => {
        void copyText(value);
        setCopied(true);
        if (copiedTimer.current) clearTimeout(copiedTimer.current);
        copiedTimer.current = setTimeout(() => setCopied(false), 1500);
      }}
      className="relative inline-flex max-w-full items-center gap-1 rounded border border-border bg-surface px-2 py-0.5 text-[11px] text-muted hover:border-border-hover hover:text-fg"
    >
      <span className="shrink-0 opacity-70">{label}</span>
      <span className={`min-w-0 truncate ${mono ? "font-mono" : ""}`}>
        {value}
      </span>
      {(hovering || copied) && (
        <span className="absolute inset-0 flex items-center justify-center gap-1 rounded bg-surface/50 text-fg backdrop-blur-sm">
          {copied ? (
            <Check size={12} strokeWidth={2} className="shrink-0 text-accent" />
          ) : (
            <Copy size={12} strokeWidth={1.75} className="shrink-0" />
          )}
          <span className="shrink-0">{copied ? "copied" : "copy"}</span>
        </span>
      )}
    </button>
  );
}

function PayloadSection({
  title,
  legacy,
  preview,
  blobRef,
  bytes,
  captureError,
  truncated,
}: {
  title: string;
  legacy?: string;
  preview?: string;
  blobRef?: string;
  bytes?: string;
  captureError?: string;
  truncated?: string;
}) {
  const [full, setFull] = useState<string | null>(null);
  const [loadingFull, setLoadingFull] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    setFull(null);
    setLoadError(null);
  }, [blobRef, legacy, preview]);

  // Prefer full blob, then legacy inline body, then preview.
  const display =
    full ??
    (legacy
      ? prettyValue("debrix.messages", legacy)
      : preview
        ? prettyValue("debrix.messages.preview", preview)
        : null);

  // Only fetch blob when we don't already have a full inline body (small payloads).
  const needsBlob =
    Boolean(blobRef) && !full && (!legacy || truncated === "true");

  const loadFull = async () => {
    if (!blobRef) return;
    setLoadingFull(true);
    setLoadError(null);
    try {
      const text = await invoke<string>("get_payload_text", { blobRef });
      try {
        setFull(JSON.stringify(JSON.parse(text), null, 2));
      } catch {
        setFull(text);
      }
    } catch (err) {
      setLoadError(String(err));
    } finally {
      setLoadingFull(false);
    }
  };

  if (!display && !blobRef && !captureError) return null;

  return (
    <section className="mb-4">
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <h3 className="text-[10px] uppercase tracking-wider text-muted">
          {title}
        </h3>
        {bytes ? (
          <span className="text-[10px] text-muted">
            {formatBytes(Number(bytes) || 0)}
          </span>
        ) : null}
        {truncated === "true" ? (
          <span className="rounded border border-warning-border px-1.5 py-0.5 text-[10px] text-warning-fg">
            truncated
          </span>
        ) : null}
        {needsBlob ? (
          <button
            type="button"
            onClick={() => void loadFull()}
            disabled={loadingFull}
            className="rounded border border-border-strong px-2 py-0.5 text-[11px] text-fg hover:border-accent disabled:opacity-50"
          >
            {loadingFull ? "Loading…" : "Load full"}
          </button>
        ) : null}
      </div>
      {captureError ? (
        <p className="mb-2 text-xs text-warning-fg">Capture: {captureError}</p>
      ) : null}
      {loadError ? (
        <p className="mb-2 text-xs text-danger-fg">{loadError}</p>
      ) : null}
      {display ? (
        <pre className="max-h-[40vh] overflow-auto rounded bg-surface-deep p-3 font-mono text-xs text-fg whitespace-pre-wrap">
          {display}
        </pre>
      ) : (
        <p className="text-sm text-muted">
          Preview unavailable. {blobRef ? "Use Load full." : null}
        </p>
      )}
    </section>
  );
}

function buildAddMockPrefill(
  span: SpanDetailData["span"],
  attributes: { key: string; value: string }[],
): AddMockFromSpan | null {
  const kindRaw = span.debrixKind ?? attr(attributes, "debrix.span.kind");
  if (kindRaw !== "tool" && kindRaw !== "mcp") return null;
  const name =
    attr(attributes, "debrix.tool.name") ||
    attr(attributes, "debrix.mcp.tool") ||
    span.name;
  if (!name.trim()) return null;
  const server = attr(attributes, "debrix.mcp.server");
  const input = attr(attributes, "debrix.replay.input");
  const output = attr(attributes, "debrix.replay.output");
  let matchArgsText: string | undefined;
  if (input) {
    try {
      matchArgsText = JSON.stringify(JSON.parse(input), null, 2);
    } catch {
      matchArgsText = input;
    }
  }
  return {
    kind: kindRaw,
    name,
    server: kindRaw === "mcp" ? server : undefined,
    matchArgsText,
    resultText: output,
  };
}

export function SpanDetail({ detail, loading, onClose, onAddMock }: Props) {
  const [tab, setTab] = useState<"details" | "raw">("details");

  if (loading) {
    return (
      <div className="flex h-full flex-col">
        <div className="border-b border-border px-3 py-2 text-[10px] uppercase tracking-wider text-muted">
          Detail
        </div>
        <div className="flex flex-col gap-2 px-4 py-4" aria-busy="true">
          <div className="h-3 w-2/3 animate-pulse rounded bg-surface-hover" />
          <div className="h-3 w-full animate-pulse rounded bg-surface-hover" />
          <div className="h-3 w-4/5 animate-pulse rounded bg-surface-hover" />
        </div>
      </div>
    );
  }

  if (!detail) {
    return (
      <div className="flex h-full flex-col">
        <div className="flex items-center justify-end border-b border-border px-3 py-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded px-2 py-1 text-sm text-muted transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
        <div className="px-4 py-6 text-sm text-muted">
          Select a span to inspect messages and attributes.
        </div>
      </div>
    );
  }

  const { span, attributes, events } = detail;
  const duration = span.endTimeUnixNano - span.startTimeUnixNano;
  const errorSummary = attributes.find((a) => a.key === "debrix.error.summary");
  const mockPrefill = buildAddMockPrefill(span, attributes);

  const messageKeys = new Set([
    "debrix.messages",
    "debrix.messages.preview",
    "debrix.messages.blob_ref",
    "debrix.messages.bytes",
    "debrix.messages.chars",
    "debrix.messages.count",
    "debrix.messages.truncated",
    "debrix.messages.capture_error",
    "debrix.response",
    "debrix.response.preview",
    "debrix.response.blob_ref",
    "debrix.response.bytes",
    "debrix.response.chars",
    "debrix.response.truncated",
    "debrix.response.capture_error",
    "debrix.error.summary",
  ]);

  const otherAttrs = attributes.filter((a) => !messageKeys.has(a.key));

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-start justify-between gap-2 border-b border-border px-3 py-2">
        <div className="min-w-0">
          <h2 className="truncate text-sm font-medium text-fg">{span.name}</h2>
          <p className="mt-0.5 text-[10px] uppercase tracking-wider text-muted">
            {span.debrixKind ?? "span"} · {statusLabel(span.statusCode)} ·{" "}
            {formatDurationNs(duration)}
            {span.mocked || attr(attributes, "debrix.mocked") === "true"
              ? " · mocked"
              : ""}
            {span.replayed || attr(attributes, "debrix.replayed") === "true"
              ? " · replayed"
              : ""}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {mockPrefill &&
          onAddMock &&
          !span.mocked &&
          attr(attributes, "debrix.mocked") !== "true" &&
          !span.replayed &&
          attr(attributes, "debrix.replayed") !== "true" ? (
            <button
              type="button"
              onClick={() => onAddMock(mockPrefill)}
              className="rounded border border-accent/40 bg-accent/10 px-2 py-1 text-[11px] text-fg hover:bg-accent/20"
              title="Create a Tool Mock from this span"
            >
              Add mock
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => void copyText(span.spanId)}
            className="rounded px-2 py-1 text-[11px] text-muted hover:bg-surface-hover hover:text-fg"
            title="Copy span id"
          >
            Copy
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-1 text-sm text-muted hover:bg-surface-hover hover:text-fg"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
      </div>

      {span.mocked || attr(attributes, "debrix.mocked") === "true" ? (
        <div className="border-b border-accent/30 bg-accent/10 px-3 py-2 text-xs text-fg">
          Result from a Tool Mocker rule (not the real implementation).
          {attr(attributes, "debrix.replay.output") ? (
            <pre className="mt-1 max-h-28 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-muted">
              {attr(attributes, "debrix.replay.output")}
            </pre>
          ) : null}
        </div>
      ) : null}

      {span.replayed || attr(attributes, "debrix.replayed") === "true" ? (
        <div className="border-b border-kind-tool/40 bg-kind-tool/10 px-3 py-2 text-xs text-fg">
          Result from Deterministic Replay (recorded tool tape, not the live
          implementation).
          {attr(attributes, "debrix.replay.output") ? (
            <pre className="mt-1 max-h-28 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-muted">
              {attr(attributes, "debrix.replay.output")}
            </pre>
          ) : null}
        </div>
      ) : null}

      <div className="flex flex-wrap gap-1.5 border-b border-border px-3 py-2">
        {span.debrixKind ? <Pill label="kind" value={span.debrixKind} /> : null}
        {span.mocked || attr(attributes, "debrix.mocked") === "true" ? (
          <Pill label="mocked" value="true" />
        ) : null}
        {span.replayed || attr(attributes, "debrix.replayed") === "true" ? (
          <Pill label="replayed" value="true" />
        ) : null}
        {span.serviceName ? (
          <Pill label="service" value={span.serviceName} />
        ) : null}
        <Pill label="trace_id" value={span.traceId} mono />
        <Pill label="span_id" value={span.spanId} mono />
      </div>

      <div className="flex gap-1 border-b border-border px-3">
        {(
          [
            ["details", "Details"],
            ["raw", "Raw"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => setTab(id)}
            className={
              tab === id
                ? "border-b-2 border-accent px-2 py-1.5 text-xs text-fg"
                : "border-b-2 border-transparent px-2 py-1.5 text-xs text-muted hover:text-fg"
            }
          >
            {label}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-auto px-4 py-3">
        {tab === "raw" ? (
          <pre className="overflow-auto rounded bg-surface-deep p-3 font-mono text-[11px] text-fg whitespace-pre-wrap">
            {JSON.stringify(detail, null, 2)}
          </pre>
        ) : (
          <>
            {span.statusMessage ? (
              <p className="mb-3 text-sm text-danger-fg/90">
                {span.statusMessage}
              </p>
            ) : null}
            {errorSummary ? (
              <p className="mb-3 text-sm text-danger-fg">
                {errorSummary.value}
              </p>
            ) : null}

            <PayloadSection
              title="Messages"
              legacy={attr(attributes, "debrix.messages")}
              preview={attr(attributes, "debrix.messages.preview")}
              blobRef={attr(attributes, "debrix.messages.blob_ref")}
              bytes={attr(attributes, "debrix.messages.bytes")}
              captureError={attr(attributes, "debrix.messages.capture_error")}
              truncated={attr(attributes, "debrix.messages.truncated")}
            />

            <PayloadSection
              title="Response"
              legacy={attr(attributes, "debrix.response")}
              preview={attr(attributes, "debrix.response.preview")}
              blobRef={attr(attributes, "debrix.response.blob_ref")}
              bytes={attr(attributes, "debrix.response.bytes")}
              captureError={attr(attributes, "debrix.response.capture_error")}
              truncated={attr(attributes, "debrix.response.truncated")}
            />

            <section className="mb-4">
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-muted">
                Attributes
              </h3>
              {otherAttrs.length === 0 ? (
                <p className="text-sm text-muted">None</p>
              ) : (
                <dl className="space-y-2">
                  {otherAttrs.map((a) => (
                    <div key={a.key}>
                      <dt className="font-mono text-[11px] text-muted">
                        {a.key}
                      </dt>
                      <dd className="mt-0.5 break-all font-mono text-xs text-fg">
                        {a.value}
                      </dd>
                    </div>
                  ))}
                </dl>
              )}
            </section>

            <section>
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-muted">
                Events
              </h3>
              {events.length === 0 ? (
                <p className="text-sm text-muted">None</p>
              ) : (
                <ul className="space-y-2">
                  {events.map((ev, i) => (
                    <li
                      key={`${ev.name}-${ev.timeUnixNano}-${i}`}
                      className="rounded bg-inset px-2 py-1.5"
                    >
                      <div className="text-sm text-fg">{ev.name}</div>
                      {ev.attributesJson ? (
                        <pre className="mt-1 overflow-auto font-mono text-[11px] text-muted whitespace-pre-wrap">
                          {(() => {
                            try {
                              return JSON.stringify(
                                JSON.parse(ev.attributesJson),
                                null,
                                2,
                              );
                            } catch {
                              return ev.attributesJson;
                            }
                          })()}
                        </pre>
                      ) : null}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </>
        )}
      </div>
    </div>
  );
}
