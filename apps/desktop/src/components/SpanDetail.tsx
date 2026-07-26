import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, WandSparkles } from "lucide-react";
import {
  acceptFailurePayloadChunk,
  beginFailurePayloadRequest,
  initialFailurePayloadState,
  rejectFailurePayloadRequest,
} from "../lib/failurePayload";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
} from "../lib/failureUi";
import { presentPayload } from "../lib/payloadPresentation";
import { filterVisibleSpanAttributes } from "../lib/presentation";
import { formatDurationNs } from "../lib/time";
import {
  STATUS_ERROR,
  formatBytes,
  type FailurePayloadChunk,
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
  evidenceMode?: "live" | "recorded";
  payloadLoader?: (
    blobRef: string,
    offset: number,
    limit: number,
  ) => Promise<FailurePayloadChunk>;
  onEvidenceError?: (error: unknown) => void;
};

const FAILURE_PAYLOAD_CHUNK_BYTES = 256 * 1024;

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

function resolveStub(
  span: { stub?: "mock" | "replay" | null },
  attributes: { key: string; value: string }[],
): "mock" | "replay" | null {
  if (span.stub === "mock" || span.stub === "replay") return span.stub;
  const v = attr(attributes, "debrix.stub")?.toLowerCase();
  if (v === "mock" || v === "replay") return v;
  return null;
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
      className="relative inline-flex max-w-full items-center gap-1 rounded border border-border bg-surface px-2 py-0.5 text-[11px] text-muted-foreground hover:border-border-hover hover:text-fg"
    >
      <span className="shrink-0 opacity-70">{label}</span>
      <span className={`min-w-0 truncate ${mono ? "font-mono" : ""}`}>
        {value}
      </span>
      {(hovering || copied) && (
        <span className="absolute inset-0 flex items-center justify-center gap-1 rounded bg-surface/50 text-fg backdrop-blur-sm">
          {copied ? (
            <Check
              size={12}
              strokeWidth={2}
              className="shrink-0 text-accent-foreground"
            />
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
  evidenceMode,
  payloadLoader,
  onEvidenceError,
}: {
  title: string;
  legacy?: string;
  preview?: string;
  blobRef?: string;
  bytes?: string;
  captureError?: string;
  truncated?: string;
  evidenceMode: "live" | "recorded";
  payloadLoader?: Props["payloadLoader"];
  onEvidenceError?: Props["onEvidenceError"];
}) {
  const [full, setFull] = useState<string | null>(null);
  const [beautified, setBeautified] = useState(true);
  const [loadingFull, setLoadingFull] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [recorded, setRecorded] = useState(() =>
    initialFailurePayloadState(blobRef ?? ""),
  );
  const requestId = useRef(0);
  const recordedRequestInFlight = useRef(false);

  useEffect(() => {
    setFull(null);
    setBeautified(true);
    setLoadError(null);
    requestId.current += 1;
    recordedRequestInFlight.current = false;
    setRecorded(initialFailurePayloadState(blobRef ?? ""));
  }, [blobRef, legacy, preview]);

  // Recorded chunks and inline values are both from the frozen snapshot.
  const source =
    (recorded.text ? recorded.text : null) ?? full ?? legacy ?? preview ?? null;
  const presentation = source
    ? presentPayload(source, beautified && (!recorded.text || recorded.done))
    : null;
  const display = presentation?.text ?? null;

  const needsBlob =
    Boolean(blobRef) &&
    (evidenceMode === "recorded"
      ? Boolean(payloadLoader) && !recorded.done
      : !full && (!legacy || truncated === "true"));

  const loadFull = async () => {
    if (!blobRef) return;
    if (evidenceMode === "recorded") {
      if (
        !payloadLoader ||
        recorded.loading ||
        recorded.done ||
        recordedRequestInFlight.current
      ) {
        return;
      }
      const nextRequestId = ++requestId.current;
      const offset = recorded.nextOffset;
      recordedRequestInFlight.current = true;
      setRecorded((current) =>
        beginFailurePayloadRequest(current, nextRequestId),
      );
      try {
        const chunk = await payloadLoader(
          blobRef,
          offset,
          FAILURE_PAYLOAD_CHUNK_BYTES,
        );
        setRecorded((current) =>
          acceptFailurePayloadChunk(current, nextRequestId, chunk),
        );
      } catch (error) {
        if (requestId.current !== nextRequestId) return;
        const structured = coerceFailureServiceError(error);
        if (structured?.code === "EVIDENCE_CORRUPT") {
          setRecorded(initialFailurePayloadState(blobRef));
          onEvidenceError?.(structured);
          return;
        }
        const presentation = structured
          ? presentFailureError(structured)
          : presentUnknownFailureError();
        setRecorded((current) =>
          rejectFailurePayloadRequest(
            current,
            nextRequestId,
            presentation.message,
          ),
        );
      } finally {
        if (requestId.current === nextRequestId) {
          recordedRequestInFlight.current = false;
        }
      }
      return;
    }
    setLoadingFull(true);
    setLoadError(null);
    try {
      const text = await invoke<string>("get_payload_text", { blobRef });
      setFull(text);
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
        <h3 className="text-[10px] uppercase tracking-wider text-muted-foreground">
          {title}
        </h3>
        {bytes ? (
          <span className="text-[10px] text-muted-foreground">
            {formatBytes(Number(bytes) || 0)}
          </span>
        ) : null}
        {evidenceMode === "recorded" && recorded.nextOffset > 0 ? (
          <span className="text-[10px] text-muted-foreground">
            Loaded {formatBytes(recorded.nextOffset)}
            {recorded.totalBytes != null
              ? ` of ${formatBytes(recorded.totalBytes)}`
              : ""}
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
            disabled={loadingFull || recorded.loading}
            className="rounded border border-border-strong px-2 py-0.5 text-[11px] text-fg hover:border-ring disabled:opacity-50"
          >
            {loadingFull || recorded.loading
              ? "Loading…"
              : evidenceMode === "recorded"
                ? recorded.error
                  ? "Retry"
                  : recorded.nextOffset > 0
                    ? "Load more"
                    : "Load recorded payload"
                : "Load full"}
          </button>
        ) : null}
        {presentation?.beautifiable ? (
          <button
            type="button"
            aria-pressed={beautified}
            aria-label={`Beautify ${title}`}
            title={
              beautified
                ? "Showing decoded JSON with indentation"
                : "Format decoded JSON with indentation"
            }
            onClick={() => setBeautified((current) => !current)}
            className={
              beautified
                ? "inline-flex items-center gap-1 rounded border border-ring/50 bg-accent/10 px-2 py-0.5 text-[11px] text-fg"
                : "inline-flex items-center gap-1 rounded border border-border-strong px-2 py-0.5 text-[11px] text-muted-foreground hover:border-ring hover:text-fg"
            }
          >
            <WandSparkles size={12} aria-hidden="true" />
            Beautify
          </button>
        ) : null}
      </div>
      {captureError ? (
        <p className="mb-2 text-xs text-warning-fg">Capture: {captureError}</p>
      ) : null}
      {loadError || recorded.error ? (
        <p className="mb-2 text-xs text-danger-fg">
          {recorded.error ?? loadError}
        </p>
      ) : null}
      {display ? (
        <pre className="max-h-[40vh] overflow-auto rounded bg-surface-deep p-3 font-mono text-xs text-fg whitespace-pre-wrap">
          {display}
        </pre>
      ) : (
        <p className="text-sm text-muted-foreground">
          Preview unavailable.{" "}
          {blobRef
            ? evidenceMode === "recorded"
              ? "Load the recorded payload."
              : "Use Load full."
            : null}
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

export function SpanDetail({
  detail,
  loading,
  onClose,
  onAddMock,
  evidenceMode = "live",
  payloadLoader,
  onEvidenceError,
}: Props) {
  const [tab, setTab] = useState<"details" | "raw">("details");

  if (loading) {
    return (
      <div className="flex h-full flex-col">
        <div className="border-b border-border px-3 py-2 text-[10px] uppercase tracking-wider text-muted-foreground">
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
            className="cursor-pointer rounded px-2 py-1 text-sm text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
        <div className="px-4 py-6 text-sm text-muted-foreground">
          Select a span to inspect messages and attributes.
        </div>
      </div>
    );
  }

  const { span, attributes, events } = detail;
  const duration = span.endTimeUnixNano - span.startTimeUnixNano;
  const stub = resolveStub(span, attributes);
  const errorSummary = attributes.find((a) => a.key === "debrix.error.summary");
  const mockPrefill = buildAddMockPrefill(span, attributes);

  const otherAttrs = filterVisibleSpanAttributes(span.debrixKind, attributes);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-start justify-between gap-2 border-b border-border px-3 py-2">
        <div className="min-w-0">
          <h2 className="truncate text-sm font-medium text-fg">{span.name}</h2>
          <p className="mt-0.5 text-[10px] uppercase tracking-wider text-muted-foreground">
            {span.debrixKind ?? "span"} · {statusLabel(span.statusCode)} ·{" "}
            {formatDurationNs(duration)}
            {evidenceMode === "recorded" ? " · Recorded" : ""}
            {stub === "mock" ? " · mocked" : ""}
            {stub === "replay" ? " · replayed" : ""}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {evidenceMode === "live" &&
          mockPrefill &&
          onAddMock &&
          stub == null ? (
            <button
              type="button"
              onClick={() => onAddMock(mockPrefill)}
              className="rounded border border-ring/40 bg-accent/10 px-2 py-1 text-[11px] text-fg hover:bg-accent/20"
              title="Create a Tool Mock from this span"
            >
              Add mock
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => void copyText(span.spanId)}
            className="rounded px-2 py-1 text-[11px] text-muted-foreground hover:bg-surface-hover hover:text-fg"
            title="Copy span id"
          >
            Copy
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded px-2 py-1 text-sm text-muted-foreground hover:bg-surface-hover hover:text-fg"
            aria-label="Close detail panel"
          >
            ×
          </button>
        </div>
      </div>

      {stub === "mock" ? (
        <div className="border-b border-ring/30 bg-accent/10 px-3 py-2 text-xs text-fg">
          Result from a Tool Mocker rule (not the real implementation).
          {attr(attributes, "debrix.replay.output") ? (
            <pre className="mt-1 max-h-28 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-muted-foreground">
              {attr(attributes, "debrix.replay.output")}
            </pre>
          ) : null}
        </div>
      ) : null}

      {stub === "replay" ? (
        <div className="border-b border-kind-tool/40 bg-kind-tool/10 px-3 py-2 text-xs text-fg">
          Result from Deterministic Replay (recorded tool tape, not the live
          implementation).
          {attr(attributes, "debrix.replay.output") ? (
            <pre className="mt-1 max-h-28 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-muted-foreground">
              {attr(attributes, "debrix.replay.output")}
            </pre>
          ) : null}
        </div>
      ) : null}

      <div className="flex flex-wrap gap-1.5 border-b border-border px-3 py-2">
        {span.debrixKind ? <Pill label="kind" value={span.debrixKind} /> : null}
        {stub ? <Pill label="stub" value={stub} /> : null}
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
                ? "border-b-2 border-ring px-2 py-1.5 text-xs text-fg"
                : "border-b-2 border-transparent px-2 py-1.5 text-xs text-muted-foreground hover:text-fg"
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
              title={span.debrixKind === "llm" ? "Request" : "Messages"}
              legacy={attr(attributes, "debrix.messages")}
              preview={attr(attributes, "debrix.messages.preview")}
              blobRef={attr(attributes, "debrix.messages.blob_ref")}
              bytes={attr(attributes, "debrix.messages.bytes")}
              captureError={attr(attributes, "debrix.messages.capture_error")}
              truncated={attr(attributes, "debrix.messages.truncated")}
              evidenceMode={evidenceMode}
              payloadLoader={payloadLoader}
              onEvidenceError={onEvidenceError}
            />

            <PayloadSection
              title="Response"
              legacy={attr(attributes, "debrix.response")}
              preview={attr(attributes, "debrix.response.preview")}
              blobRef={attr(attributes, "debrix.response.blob_ref")}
              bytes={attr(attributes, "debrix.response.bytes")}
              captureError={attr(attributes, "debrix.response.capture_error")}
              truncated={attr(attributes, "debrix.response.truncated")}
              evidenceMode={evidenceMode}
              payloadLoader={payloadLoader}
              onEvidenceError={onEvidenceError}
            />

            <section className="mb-4">
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-muted-foreground">
                Attributes
              </h3>
              {otherAttrs.length === 0 ? (
                <p className="text-sm text-muted-foreground">None</p>
              ) : (
                <dl className="space-y-2">
                  {otherAttrs.map((a, index) => (
                    <div key={`${a.ordinal ?? index}-${a.key}-${index}`}>
                      <dt className="font-mono text-[11px] text-muted-foreground">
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
              <h3 className="mb-2 text-[10px] uppercase tracking-wider text-muted-foreground">
                Events
              </h3>
              {events.length === 0 ? (
                <p className="text-sm text-muted-foreground">None</p>
              ) : (
                <ul className="space-y-2">
                  {events.map((ev, i) => (
                    <li
                      key={`${ev.name}-${ev.timeUnixNano}-${i}`}
                      className="rounded bg-inset px-2 py-1.5"
                    >
                      <div className="text-sm text-fg">{ev.name}</div>
                      {ev.attributesJson ? (
                        <pre className="mt-1 overflow-auto font-mono text-[11px] text-muted-foreground whitespace-pre-wrap">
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
