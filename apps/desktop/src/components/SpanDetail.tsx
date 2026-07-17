import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { formatDurationNs } from "../lib/time";
import {
  STATUS_ERROR,
  formatBytes,
  type SpanDetail as SpanDetailData,
} from "../lib/types";

type Props = {
  detail: SpanDetailData | null;
  loading: boolean;
  onClose: () => void;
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
  return (
    <button
      type="button"
      title={`Copy ${label}`}
      onClick={() => void copyText(value)}
      className="inline-flex max-w-full items-center gap-1 rounded border border-white/12 bg-black/25 px-2 py-0.5 text-[11px] text-[var(--muted)] hover:border-white/25 hover:text-[var(--fg)]"
    >
      <span className="shrink-0 opacity-70">{label}</span>
      <span className={`min-w-0 truncate ${mono ? "font-mono" : ""}`}>
        {value}
      </span>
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
    Boolean(blobRef) &&
    !full &&
    (!legacy || truncated === "true");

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
        <h3 className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
          {title}
        </h3>
        {bytes ? (
          <span className="text-[10px] text-[var(--muted)]">
            {formatBytes(Number(bytes) || 0)}
          </span>
        ) : null}
        {truncated === "true" ? (
          <span className="rounded border border-amber-500/40 px-1.5 py-0.5 text-[10px] text-amber-200">
            truncated
          </span>
        ) : null}
        {needsBlob ? (
          <button
            type="button"
            onClick={() => void loadFull()}
            disabled={loadingFull}
            className="rounded border border-white/20 px-2 py-0.5 text-[11px] text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-50"
          >
            {loadingFull ? "Loading…" : "Load full"}
          </button>
        ) : null}
      </div>
      {captureError ? (
        <p className="mb-2 text-xs text-amber-200">Capture: {captureError}</p>
      ) : null}
      {loadError ? (
        <p className="mb-2 text-xs text-red-200">{loadError}</p>
      ) : null}
      {display ? (
        <pre className="max-h-[40vh] overflow-auto rounded bg-black/30 p-3 font-mono text-xs text-[var(--fg)] whitespace-pre-wrap">
          {display}
        </pre>
      ) : (
        <p className="text-sm text-[var(--muted)]">
          Preview unavailable. {blobRef ? "Use Load full." : null}
        </p>
      )}
    </section>
  );
}

export function SpanDetail({ detail, loading, onClose }: Props) {
  const [tab, setTab] = useState<"details" | "raw">("details");

  if (loading) {
    return (
      <div className="px-4 py-6 text-sm text-[var(--muted)]">Loading…</div>
    );
  }

  if (!detail) {
    return (
      <div className="flex h-full flex-col">
        <div className="flex items-center justify-end border-b border-white/10 px-3 py-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-1 text-sm text-[var(--muted)] hover:bg-white/5 hover:text-[var(--fg)]"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
        <div className="px-4 py-6 text-sm text-[var(--muted)]">
          Click a span in the waterfall to inspect attributes, messages, and
          errors.
        </div>
      </div>
    );
  }

  const { span, attributes, events } = detail;
  const duration = span.endTimeUnixNano - span.startTimeUnixNano;
  const errorSummary = attributes.find((a) => a.key === "debrix.error.summary");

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
      <div className="flex items-start justify-between gap-2 border-b border-white/10 px-3 py-2">
        <div className="min-w-0">
          <h2 className="truncate text-sm font-medium text-[var(--fg)]">
            {span.name}
          </h2>
          <p className="mt-0.5 text-[10px] uppercase tracking-wider text-[var(--muted)]">
            {span.debrixKind ?? "span"} · {statusLabel(span.statusCode)} ·{" "}
            {formatDurationNs(duration)}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => void copyText(span.spanId)}
            className="rounded px-2 py-1 text-[11px] text-[var(--muted)] hover:bg-white/5 hover:text-[var(--fg)]"
            title="Copy span id"
          >
            Copy
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-1 text-sm text-[var(--muted)] hover:bg-white/5 hover:text-[var(--fg)]"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
      </div>

      <div className="flex flex-wrap gap-1.5 border-b border-white/10 px-3 py-2">
        {span.debrixKind ? (
          <Pill label="kind" value={span.debrixKind} />
        ) : null}
        {span.serviceName ? (
          <Pill label="service" value={span.serviceName} />
        ) : null}
        <Pill label="trace_id" value={span.traceId} mono />
        <Pill label="span_id" value={span.spanId} mono />
      </div>

      <div className="flex gap-1 border-b border-white/10 px-3">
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
                ? "border-b-2 border-[var(--accent)] px-2 py-1.5 text-xs text-[var(--fg)]"
                : "border-b-2 border-transparent px-2 py-1.5 text-xs text-[var(--muted)] hover:text-[var(--fg)]"
            }
          >
            {label}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-auto px-4 py-3">
        {tab === "raw" ? (
          <pre className="overflow-auto rounded bg-black/30 p-3 font-mono text-[11px] text-[var(--fg)] whitespace-pre-wrap">
            {JSON.stringify(detail, null, 2)}
          </pre>
        ) : (
          <>
            {span.statusMessage ? (
              <p className="mb-3 text-sm text-red-200/90">{span.statusMessage}</p>
            ) : null}
            {errorSummary ? (
              <p className="mb-3 text-sm text-red-200">{errorSummary.value}</p>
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
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Attributes
              </h3>
              {otherAttrs.length === 0 ? (
                <p className="text-sm text-[var(--muted)]">None</p>
              ) : (
                <dl className="space-y-2">
                  {otherAttrs.map((a) => (
                    <div key={a.key}>
                      <dt className="font-mono text-[11px] text-[var(--muted)]">
                        {a.key}
                      </dt>
                      <dd className="mt-0.5 break-all font-mono text-xs text-[var(--fg)]">
                        {a.value}
                      </dd>
                    </div>
                  ))}
                </dl>
              )}
            </section>

            <section>
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Events
              </h3>
              {events.length === 0 ? (
                <p className="text-sm text-[var(--muted)]">None</p>
              ) : (
                <ul className="space-y-2">
                  {events.map((ev, i) => (
                    <li
                      key={`${ev.name}-${ev.timeUnixNano}-${i}`}
                      className="rounded bg-black/20 px-2 py-1.5"
                    >
                      <div className="text-sm text-[var(--fg)]">{ev.name}</div>
                      {ev.attributesJson ? (
                        <pre className="mt-1 overflow-auto font-mono text-[11px] text-[var(--muted)] whitespace-pre-wrap">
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
