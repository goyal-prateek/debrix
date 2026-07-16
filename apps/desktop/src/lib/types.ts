export type TraceRow = {
  traceId: string;
  serviceName?: string | null;
  agentName?: string | null;
  startedAtNs?: number | null;
  endedAtNs?: number | null;
  durationNs?: number | null;
  spanCount: number;
  hasError: boolean;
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

export type TimeRange = "all" | "15m" | "1h";

export type TraceFilters = {
  agentName: string;
  timeRange: TimeRange;
};

export type WaterfallNode = {
  span: SpanRow;
  depth: number;
  children: WaterfallNode[];
};

/** OTel StatusCode::Error */
export const STATUS_ERROR = 2;
