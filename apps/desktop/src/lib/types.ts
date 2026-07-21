export type TraceRow = {
  traceId: string;
  serviceName?: string | null;
  agentName?: string | null;
  startedAtNs?: number | null;
  endedAtNs?: number | null;
  durationNs?: number | null;
  spanCount: number;
  hasError: boolean;
  manualFailed?: boolean;
};

export type SpanRow = {
  spanId: string;
  traceId: string;
  parentSpanId?: string | null;
  name: string;
  debrixKind?: string | null;
  statusCode: number;
  statusMessage?: string | null;
  startTimeUnixNano: number;
  endTimeUnixNano: number;
  serviceName?: string | null;
  /** `mock` | `replay` when the result was stubbed; omitted when live. */
  stub?: "mock" | "replay" | null;
}

export type ReplayTapeEntry = {
  kind: string;
  name: string;
  server?: string | null;
  sequenceIndex: number;
  outputJson: string;
  enabled?: boolean;
  spanId?: string | null;
  preview?: string | null;
};

export type ReplaySession = {
  id: string;
  sourceTraceId: string;
  mode: string;
  status: string;
  resultTraceId?: string | null;
  agentName?: string | null;
  tape: ReplayTapeEntry[];
  cursor: Record<string, number>;
  consumed: number;
  tapeLen: number;
  llmPinned?: number;
  llmTotal?: number;
  diffJson?: string | null;
  createdAt: string;
  updatedAt: string;
  completedAt?: string | null;
};

export type ReplayMode = "tools_only" | "with_llm";

export type ReplayDiff = {
  summary?: string;
  sourceStatus?: string;
  resultStatus?: string | null;
  sourceErrorSummary?: string | null;
  resultErrorSummary?: string | null;
};

export function parseReplayDiff(raw: string | null | undefined): ReplayDiff | null {
  if (!raw) return null;
  try {
    const v = JSON.parse(raw) as ReplayDiff;
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
};

export type AttributeRow = {
  key: string;
  value: string;
};

export type SpanEventRow = {
  name: string;
  timeUnixNano: number;
  attributesJson?: string | null;
};

export type SpanDetail = {
  span: SpanRow;
  attributes: AttributeRow[];
  events: SpanEventRow[];
};

export type TimelineBucket = {
  startNs: number;
  endNs: number;
  count: number;
  errorCount: number;
};

export type RelativeTimeRange =
  | "5m"
  | "15m"
  | "30m"
  | "1h"
  | "6h"
  | "12h"
  | "1d"
  | "2d"
  | "7d"
  | "14d"
  | "30d";

export type TimeRange = RelativeTimeRange | "all" | "custom";

export type TraceFilters = {
  agentName: string;
  timeRange: TimeRange;
  failedOnly: boolean;
  /** Absolute bounds when `timeRange === "custom"`. */
  customFromNs: number | null;
  customToNs: number | null;
};

export type WaterfallNode = {
  span: SpanRow;
  depth: number;
  children: WaterfallNode[];
};

/** OTel StatusCode::Error */
export const STATUS_ERROR = 2;

export type HealthSnapshot = {
  lastIngestError?: string | null;
  lastPayloadError?: string | null;
  pendingIngest: number;
  payloadsBytes: number;
  dbBytes: number;
};

export type PayloadMeta = {
  sha256: string;
  path: string;
  bytes: number;
  originalBytes?: number | null;
  kind?: string | null;
  serviceName?: string | null;
  agentName?: string | null;
  traceId?: string | null;
  truncated: boolean;
};

export type MemoryAgent = {
  agentName: string;
  payloadBytes: number;
  payloadCount: number;
  conversationCount: number;
};

export type MemorySummary = {
  /** Uncompressed logical size (SUM of payload index `bytes`). */
  totalPayloadBytes: number;
  totalPayloadCount: number;
  /** Gzipped blob store size on disk (same as header badge). */
  payloadsDiskBytes: number;
  dbBytes: number;
  agents: MemoryAgent[];
};

export type MemoryConversation = {
  traceId: string;
  agentName?: string | null;
  serviceName?: string | null;
  title?: string | null;
  startedAtNs?: number | null;
  hasError: boolean;
  payloadBytes: number;
  payloadCount: number;
};

export type AppIconPreference = "light" | "dark";

export type AppSettings = {
  /** Desktop app icon shown in the macOS Dock. */
  appIcon?: AppIconPreference;
  truncateCharsPerMessage: number;
  /** Master Tool Mocker switch; per-rule enabled flags are preserved when false. */
  mocksEnabled?: boolean;
  /** When false, Replay UI only offers tools_only (Mode A). */
  advancedReplayEnabled?: boolean;
  otlpPort?: number;
  mcpPort?: number;
};

export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}
