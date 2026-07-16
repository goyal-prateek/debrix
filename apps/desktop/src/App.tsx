import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { TraceFiltersBar } from "./components/TraceFilters";
import { TraceList } from "./components/TraceList";
import { Waterfall } from "./components/Waterfall";
import { SpanDetail } from "./components/SpanDetail";
import { timeRangeToFromNs } from "./lib/time";
import type {
  SpanDetail as SpanDetailData,
  SpanRow,
  TraceFilters,
  TraceRow,
} from "./lib/types";

const DEFAULT_FILTERS: TraceFilters = {
  failedOnly: false,
  agentName: "",
  timeRange: "all",
};

function App() {
  const [filters, setFilters] = useState<TraceFilters>(DEFAULT_FILTERS);
  const [traces, setTraces] = useState<TraceRow[]>([]);
  const [spans, setSpans] = useState<SpanRow[]>([]);
  const [detail, setDetail] = useState<SpanDetailData | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [selectedTraceId, setSelectedTraceId] = useState<string | null>(null);
  const [selectedSpanId, setSelectedSpanId] = useState<string | null>(null);
  const [dbCount, setDbCount] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const selectedTraceIdRef = useRef<string | null>(null);
  const selectedSpanIdRef = useRef<string | null>(null);
  const detailRequestIdRef = useRef(0);

  selectedTraceIdRef.current = selectedTraceId;
  selectedSpanIdRef.current = selectedSpanId;

  const loadSpans = useCallback(async (traceId: string) => {
    try {
      const rows = await invoke<SpanRow[]>("list_spans_for_trace", { traceId });
      // Drop stale responses if the user switched traces mid-flight.
      if (selectedTraceIdRef.current !== traceId) return;
      setSpans(rows);
      setSelectedSpanId((prev) => {
        if (rows.length === 0) return null;
        if (prev && rows.some((s) => s.spanId === prev)) return prev;
        return rows[0].spanId;
      });
      setError(null);
    } catch (err) {
      if (selectedTraceIdRef.current !== traceId) return;
      setError(String(err));
      setSpans([]);
    }
  }, []);

  const loadDetail = useCallback(async (spanId: string) => {
    const requestId = ++detailRequestIdRef.current;
    setDetailLoading(true);
    try {
      const row = await invoke<SpanDetailData | null>("get_span_detail", {
        spanId,
      });
      if (detailRequestIdRef.current !== requestId) return;
      if (selectedSpanIdRef.current !== spanId) return;
      setDetail(row);
      setError(null);
    } catch (err) {
      if (detailRequestIdRef.current !== requestId) return;
      if (selectedSpanIdRef.current !== spanId) return;
      setError(String(err));
      setDetail(null);
    } finally {
      if (detailRequestIdRef.current === requestId) {
        setDetailLoading(false);
      }
    }
  }, []);

  const refreshTraces = useCallback(async () => {
    try {
      const fromNs = timeRangeToFromNs(filters.timeRange);
      const [rows, count] = await Promise.all([
        invoke<TraceRow[]>("list_traces", {
          limit: 100,
          failedOnly: filters.failedOnly,
          agentName: filters.agentName.trim() || null,
          fromNs,
          toNs: null,
        }),
        invoke<number>("db_span_count"),
      ]);
      setTraces(rows);
      setDbCount(count);
      setError(null);

      const prevTraceId = selectedTraceIdRef.current;
      let nextTraceId: string | null = null;
      if (rows.length > 0) {
        nextTraceId =
          prevTraceId && rows.some((t) => t.traceId === prevTraceId)
            ? prevTraceId
            : rows[0].traceId;
      }

      // Programmatic selection (filters / empty → first) must clear stale span.
      if (nextTraceId !== prevTraceId) {
        setSelectedSpanId(null);
        setDetail(null);
      }
      setSelectedTraceId(nextTraceId);

      // Keep waterfall live while an agent is still exporting into the open trace.
      if (nextTraceId) {
        await loadSpans(nextTraceId);
      } else {
        setSpans([]);
        setSelectedSpanId(null);
        setDetail(null);
      }
    } catch (err) {
      setError(String(err));
    }
  }, [filters, loadSpans]);

  useEffect(() => {
    void refreshTraces();
    const id = window.setInterval(() => void refreshTraces(), 2000);
    return () => window.clearInterval(id);
  }, [refreshTraces]);

  useEffect(() => {
    if (!selectedTraceId) {
      setSpans([]);
      setSelectedSpanId(null);
      setDetail(null);
      return;
    }
    void loadSpans(selectedTraceId);
  }, [selectedTraceId, loadSpans]);

  useEffect(() => {
    if (!selectedSpanId) {
      setDetail(null);
      return;
    }
    void loadDetail(selectedSpanId);
  }, [selectedSpanId, loadDetail]);

  const selectedTrace = traces.find((t) => t.traceId === selectedTraceId);

  return (
    <div className="flex h-full min-h-full flex-col">
      <header className="flex items-end justify-between gap-4 border-b border-white/10 px-5 py-4">
        <div>
          <p className="mb-1 text-xs tracking-[0.2em] text-[var(--muted)] uppercase">
            Phase 1 · Observe
          </p>
          <h1 className="text-2xl font-semibold tracking-tight text-[var(--fg)]">
            Debrix
          </h1>
          <p className="mt-1 text-xs text-[var(--muted)]">
            OTLP/HTTP :4318 · {dbCount ?? "—"} span(s) · {traces.length}{" "}
            trace(s) shown
          </p>
        </div>
        <button
          type="button"
          onClick={() => void refreshTraces()}
          className="rounded border border-white/20 px-3 py-1.5 text-sm text-[var(--fg)] hover:border-[var(--accent)]"
        >
          Refresh
        </button>
      </header>

      {error ? (
        <p className="border-b border-red-500/30 bg-red-950/40 px-5 py-2 text-sm text-red-200">
          {error}
        </p>
      ) : null}

      <div className="grid min-h-0 flex-1 grid-cols-[260px_minmax(0,1.4fr)_minmax(280px,1fr)]">
        <aside className="flex min-h-0 flex-col border-r border-white/10 bg-black/15">
          <TraceFiltersBar filters={filters} onChange={setFilters} />
          <div className="min-h-0 flex-1 overflow-auto">
            <TraceList
              traces={traces}
              selectedTraceId={selectedTraceId}
              onSelect={(id) => {
                setSelectedTraceId(id);
                setSelectedSpanId(null);
                setDetail(null);
              }}
            />
          </div>
        </aside>

        <section className="flex min-h-0 flex-col border-r border-white/10">
          <div className="flex items-center justify-between border-b border-white/10 px-3 py-2">
            <h2 className="text-xs uppercase tracking-wider text-[var(--muted)]">
              Waterfall
            </h2>
            {selectedTrace ? (
              <span className="truncate text-xs text-[var(--muted)]">
                {selectedTrace.agentName ?? selectedTrace.serviceName ?? ""}
              </span>
            ) : null}
          </div>
          <div className="min-h-0 flex-1">
            <Waterfall
              spans={spans}
              selectedSpanId={selectedSpanId}
              onSelectSpan={setSelectedSpanId}
            />
          </div>
        </section>

        <section className="flex min-h-0 flex-col bg-black/10">
          <div className="border-b border-white/10 px-4 py-2">
            <h2 className="text-xs uppercase tracking-wider text-[var(--muted)]">
              Span detail
            </h2>
          </div>
          <div className="min-h-0 flex-1">
            <SpanDetail detail={detail} loading={detailLoading} />
          </div>
        </section>
      </div>
    </div>
  );
}

export default App;
