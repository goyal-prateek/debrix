import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { PanelResizeHandle } from "./components/PanelResizeHandle";
import {
  loadRecentSql,
  SqlSearchPane,
  SqlSearchTrigger,
} from "./components/SqlSearchPane";
import { TraceFiltersBar } from "./components/TraceFilters";
import { TraceList } from "./components/TraceList";
import { TimelineHistogram } from "./components/TimelineHistogram";
import { Waterfall } from "./components/Waterfall";
import { SpanDetail } from "./components/SpanDetail";
import { ActivityRail } from "./components/ActivityRail";
import { MemoryPanel } from "./components/MemoryPanel";
import { IdeConnectionPanel } from "./components/IdeConnectionPanel";
import {
  ToolMocksPanel,
  type MockRule,
  type MockRulePrefill,
} from "./components/ToolMocksPanel";
import type { AddMockFromSpan } from "./components/SpanDetail";
import { parseDebrixDeepLink } from "./lib/deepLink";
import type { PortsStatus } from "./lib/ports";
import {
  LEFT_MAX,
  LEFT_MIN,
  LEFT_RAIL,
  loadPanelLayout,
  RIGHT_MAX,
  RIGHT_MIN,
  savePanelLayout,
  type PanelLayout,
} from "./lib/panelLayout";
import {
  initialViewWindow,
  nowNs,
  resolveTimelineBounds,
  resolveTraceTimeFilter,
  timeRangeToWindowMs,
} from "./lib/time";
import {
  type AppSettings,
  type HealthSnapshot,
  type SpanDetail as SpanDetailData,
  type SpanRow,
  type TimelineBucket,
  type TraceFilters,
  type TraceRow,
} from "./lib/types";

function mocksBadgeFrom(
  mocksEnabled: boolean,
  rules: { enabled: boolean }[],
): string {
  const enabledCount = rules.filter((r) => r.enabled).length;
  if (!mocksEnabled || enabledCount === 0) return "OFF";
  return String(enabledCount);
}

const DEFAULT_FILTERS: TraceFilters = {
  agentName: "",
  timeRange: "15m",
  failedOnly: false,
};

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

/** Bootstrap a numeric overview window (15m/1h). Never used as a filter for `all`. */
function boundedViewWindow(range: Exclude<TraceFilters["timeRange"], "all">): {
  from: number;
  to: number;
} {
  const { from, to } = initialViewWindow(range);
  return { from: from!, to: to! };
}

function App() {
  const [view, setView] = useState<"observe" | "memory" | "ide" | "mocks">(
    "observe",
  );
  const [mockPrefill, setMockPrefill] = useState<MockRulePrefill | null>(null);
  const [mocksBadge, setMocksBadge] = useState("OFF");
  const [filters, setFilters] = useState<TraceFilters>(DEFAULT_FILTERS);
  const [traces, setTraces] = useState<TraceRow[]>([]);
  const [spans, setSpans] = useState<SpanRow[]>([]);
  const [detail, setDetail] = useState<SpanDetailData | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [selectedTraceId, setSelectedTraceId] = useState<string | null>(null);
  const [selectedSpanId, setSelectedSpanId] = useState<string | null>(null);
  const [dbCount, setDbCount] = useState<number | null>(null);
  const [health, setHealth] = useState<HealthSnapshot | null>(null);
  const [ports, setPorts] = useState<PortsStatus | null>(null);
  const [highlightPorts, setHighlightPorts] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [liveEnabled, setLiveEnabled] = useState(true);
  const [sqlOpen, setSqlOpen] = useState(false);
  const [sqlDraft, setSqlDraft] = useState("");
  const [sqlRecent, setSqlRecent] = useState<string[]>(() => loadRecentSql());
  const [activeSqlWhere, setActiveSqlWhere] = useState<string | null>(null);
  const [buckets, setBuckets] = useState<TimelineBucket[]>([]);
  const initialView = boundedViewWindow("15m");
  const [viewFromNs, setViewFromNs] = useState(initialView.from);
  const [viewToNs, setViewToNs] = useState(initialView.to);
  const [selFromNs, setSelFromNs] = useState<number | null>(null);
  const [selToNs, setSelToNs] = useState<number | null>(null);
  const [layout, setLayout] = useState<PanelLayout>(() => loadPanelLayout());

  const selectedTraceIdRef = useRef<string | null>(null);
  const selectedSpanIdRef = useRef<string | null>(null);
  /** One-shot pin so deep links / MCP select survive the next refresh. */
  const pendingSelectTraceIdRef = useRef<string | null>(null);
  const detailRequestIdRef = useRef(0);
  const layoutRef = useRef(layout);
  /** Latest preset — guards stale async timeline sync after All → 15m/1h. */
  const timeRangeRef = useRef(filters.timeRange);

  selectedTraceIdRef.current = selectedTraceId;
  selectedSpanIdRef.current = selectedSpanId;
  layoutRef.current = layout;
  timeRangeRef.current = filters.timeRange;

  const selectTrace = useCallback((traceId: string) => {
    const tid = traceId.trim().toLowerCase();
    if (!tid) return;
    pendingSelectTraceIdRef.current = tid;
    selectedTraceIdRef.current = tid;
    setView("observe");
    setFilters((prev) => ({ ...prev, timeRange: "all", failedOnly: false }));
    setSelFromNs(null);
    setSelToNs(null);
    setSelectedTraceId(tid);
    setSelectedSpanId(null);
    setDetail(null);
  }, []);

  const persistLayout = useCallback(
    (next: PanelLayout | ((prev: PanelLayout) => PanelLayout)) => {
      setLayout((prev) => {
        const resolved = typeof next === "function" ? next(prev) : next;
        savePanelLayout(resolved);
        return resolved;
      });
    },
    [],
  );

  const loadSpans = useCallback(async (traceId: string) => {
    try {
      const rows = await invoke<SpanRow[]>("list_spans_for_trace", { traceId });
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

  const viewSpanRef = useRef(viewToNs - viewFromNs);
  viewSpanRef.current = Math.max(viewToNs - viewFromNs, 1);

  const refreshTimeline = useCallback(async () => {
    const requestedRange = filters.timeRange;
    try {
      const { fromNs, toNs } = resolveTimelineBounds({
        timeRange: requestedRange,
        viewFromNs,
        viewToNs,
        selFromNs,
        selToNs,
      });
      const rows = await invoke<TimelineBucket[]>("timeline_buckets", {
        fromNs,
        toNs,
        bucketCount: 60,
      });
      // Drop stale responses after the user changes the time preset.
      if (timeRangeRef.current !== requestedRange) return;
      setBuckets(rows);
      // For `all`, sync the histogram overview to the data extent (display only).
      // Re-check the ref so an in-flight All fetch cannot overwrite a 15m/1h window.
      if (
        timeRangeRef.current === "all" &&
        requestedRange === "all" &&
        selFromNs == null &&
        selToNs == null &&
        rows.length > 0
      ) {
        const from = rows[0].startNs;
        const to = rows[rows.length - 1].endNs;
        setViewFromNs((prev) => (prev === from ? prev : from));
        setViewToNs((prev) => (prev === to ? prev : to));
      }
    } catch {
      if (timeRangeRef.current === requestedRange) {
        setBuckets([]);
      }
    }
  }, [filters.timeRange, selFromNs, selToNs, viewFromNs, viewToNs]);

  const refreshTraces = useCallback(async () => {
    const requestedRange = filters.timeRange;
    const { fromNs: filterFrom, toNs: filterTo } = resolveTraceTimeFilter({
      timeRange: requestedRange,
      viewFromNs,
      viewToNs,
      selFromNs,
      selToNs,
    });
    try {
      let rows: TraceRow[];

      if (activeSqlWhere != null) {
        rows = await invoke<TraceRow[]>("query_records_where", {
          whereClause: activeSqlWhere,
          limit: 100,
          fromNs: filterFrom,
          toNs: filterTo,
        });
      } else {
        rows = await invoke<TraceRow[]>("list_traces", {
          limit: 100,
          failedOnly: filters.failedOnly,
          agentName: filters.agentName.trim() || null,
          fromNs: filterFrom,
          toNs: filterTo,
        });
      }

      const count = await invoke<number>("db_span_count");
      // Ignore stale fetches after All ↔ 15m/1h (or other filter) changes.
      if (timeRangeRef.current !== requestedRange) return;

      setTraces(rows);
      setDbCount(count);
      setError(null);

      const prevTraceId = selectedTraceIdRef.current;
      const pinned = pendingSelectTraceIdRef.current;
      if (pinned) {
        pendingSelectTraceIdRef.current = null;
      }

      let nextTraceId: string | null = null;
      if (pinned) {
        // Deep link / MCP select: keep even if outside the current list window.
        nextTraceId = pinned;
      } else if (rows.length > 0) {
        nextTraceId =
          prevTraceId && rows.some((t) => t.traceId === prevTraceId)
            ? prevTraceId
            : rows[0].traceId;
      }

      if (nextTraceId !== prevTraceId) {
        setSelectedSpanId(null);
        setDetail(null);
      }
      setSelectedTraceId(nextTraceId);

      if (nextTraceId) {
        await loadSpans(nextTraceId);
      } else {
        setSpans([]);
        setSelectedSpanId(null);
        setDetail(null);
      }

      await refreshTimeline();
    } catch (err) {
      if (timeRangeRef.current === requestedRange) {
        setError(String(err));
      }
    }
  }, [
    activeSqlWhere,
    filters,
    loadSpans,
    refreshTimeline,
    selFromNs,
    selToNs,
    viewFromNs,
    viewToNs,
  ]);

  useEffect(() => {
    void refreshTraces();
  }, [refreshTraces]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<string>("select-trace", (event) => {
      const tid = event.payload;
      if (!tid) return;
      selectTrace(tid);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [selectTrace]);

  useEffect(() => {
    const applyUrls = (urls: string[]) => {
      for (const raw of urls) {
        const link = parseDebrixDeepLink(raw);
        if (link.kind === "trace") {
          selectTrace(link.traceId);
          return;
        }
      }
    };

    let unlisten: (() => void) | undefined;
    void getCurrent()
      .then((urls) => {
        if (urls?.length) applyUrls(urls);
      })
      .catch(() => undefined);

    void onOpenUrl((urls) => {
      applyUrls(urls);
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => undefined);

    return () => {
      unlisten?.();
    };
  }, [selectTrace]);

  const refreshMocksBadge = useCallback(async () => {
    try {
      const [settings, rules] = await Promise.all([
        invoke<AppSettings>("get_app_settings"),
        invoke<MockRule[]>("list_mock_rules"),
      ]);
      setMocksBadge(
        mocksBadgeFrom(settings.mocksEnabled ?? true, rules),
      );
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    const tick = () => {
      void invoke<HealthSnapshot>("ingest_health")
        .then(setHealth)
        .catch(() => undefined);
      void invoke<PortsStatus>("ports_status")
        .then(setPorts)
        .catch(() => undefined);
      void refreshMocksBadge();
    };
    tick();
    const id = window.setInterval(tick, 3000);
    return () => window.clearInterval(id);
  }, [refreshMocksBadge]);

  // Live: slide overview to "now" for 15m/1h; for `all` just re-query unbound.
  useEffect(() => {
    if (!liveEnabled || view !== "observe") return;
    if (filters.timeRange === "all") {
      const id = window.setInterval(() => {
        void refreshTraces();
      }, 2000);
      return () => window.clearInterval(id);
    }
    // Always use the preset duration — never the current view span, which may
    // still hold the full data extent right after switching away from All.
    const windowMs = timeRangeToWindowMs(filters.timeRange);
    const spanNs =
      windowMs != null ? windowMs * 1_000_000 : viewSpanRef.current;
    const tick = () => {
      const to = nowNs();
      setViewFromNs(to - spanNs);
      setViewToNs(to);
    };
    tick();
    const id = window.setInterval(tick, 2000);
    return () => window.clearInterval(id);
  }, [liveEnabled, view, filters.timeRange, refreshTraces]);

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
    if (layoutRef.current.rightCollapsed) {
      persistLayout({ ...layoutRef.current, rightCollapsed: false });
    }
  }, [selectedSpanId, loadDetail, persistLayout]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      const typing =
        tag === "input" ||
        tag === "textarea" ||
        target?.isContentEditable === true;

      if (
        !typing &&
        (e.metaKey || e.ctrlKey) &&
        !e.altKey &&
        !e.shiftKey &&
        (e.key === "1" || e.key === "2" || e.key === "3" || e.key === "4")
      ) {
        e.preventDefault();
        setView(
          e.key === "1"
            ? "observe"
            : e.key === "2"
              ? "memory"
              : e.key === "3"
                ? "ide"
                : "mocks",
        );
        return;
      }
      if (e.key === "/" && !typing && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        setSqlOpen(true);
        return;
      }
      if (e.key === "Escape" && sqlOpen) {
        e.preventDefault();
        setSqlOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sqlOpen]);

  const selectedTrace = traces.find((t) => t.traceId === selectedTraceId);

  const leftCol = layout.leftCollapsed ? LEFT_RAIL : layout.leftWidth;
  const rightCol = layout.rightCollapsed ? 0 : layout.rightWidth;

  return (
    <div className="flex h-full overflow-hidden">
      <ActivityRail
        view={view}
        onViewChange={setView}
        payloadsBytes={health?.payloadsBytes ?? 0}
        mocksBadge={mocksBadge}
      />

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <header className="flex flex-wrap items-center gap-3 border-b border-border px-4 py-2.5">
          <div className="min-w-0">
            <h1 className="text-sm font-semibold tracking-tight text-fg">
              Debrix
              <span className="mx-1.5 font-normal text-muted">·</span>
              <span className="font-medium text-muted">
                {view === "observe"
                  ? "Observe"
                  : view === "memory"
                    ? "Memory"
                    : view === "ide"
                      ? "IDE"
                      : "Tool Mocks"}
              </span>
            </h1>
          </div>

          {view === "observe" ? (
            <SqlSearchTrigger
              activeWhere={activeSqlWhere}
              onOpen={() => setSqlOpen(true)}
            />
          ) : null}

          {view === "observe" ? (
            <div className="ml-auto flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  setLiveEnabled((v) => {
                    const next = !v;
                    if (next) {
                      setSelFromNs(null);
                      setSelToNs(null);
                      if (filters.timeRange !== "all") {
                        const { from, to } = boundedViewWindow(
                          filters.timeRange,
                        );
                        setViewFromNs(from);
                        setViewToNs(to);
                      }
                    }
                    return next;
                  });
                }}
                className={
                  liveEnabled
                    ? "inline-flex cursor-pointer items-center gap-2 rounded border border-live/40 bg-live/10 px-2.5 py-1.5 text-sm text-live transition-colors duration-150"
                    : "inline-flex cursor-pointer items-center gap-2 rounded border border-border-strong px-2.5 py-1.5 text-sm text-muted transition-colors duration-150 hover:border-border-hover"
                }
                title={
                  liveEnabled ? "Pause live refresh" : "Resume live refresh"
                }
              >
                {liveEnabled ? (
                  <>
                    <span className="live-dot inline-block h-2 w-2 rounded-full bg-live" />
                    Live
                  </>
                ) : (
                  <>
                    <span className="inline-block h-0 w-0 border-y-[5px] border-l-[8px] border-y-transparent border-l-fg" />
                    Paused
                  </>
                )}
              </button>
              <button
                type="button"
                onClick={() => void refreshTraces()}
                className="cursor-pointer rounded border border-border-strong px-2.5 py-1.5 text-sm text-fg transition-colors duration-150 hover:border-accent"
              >
                Refresh
              </button>
            </div>
          ) : null}
        </header>

        {ports?.otlp.busy || ports?.mcp.busy ? (
          <div className="flex flex-wrap items-center gap-3 border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg">
            <span className="min-w-0 flex-1">
              {ports.otlp.busy && ports.mcp.busy
                ? `Ports :${ports.otlp.port} (OTLP) and :${ports.mcp.port} (MCP) are already in use.`
                : ports.otlp.busy
                  ? `OTLP port :${ports.otlp.port} is already in use.`
                  : `MCP port :${ports.mcp.port} is already in use.`}{" "}
              Change ports or find free ones, then update your app endpoint and
              MCP config.
            </span>
            <button
              type="button"
              className="shrink-0 cursor-pointer rounded border border-danger-border px-2.5 py-1 text-xs font-medium hover:bg-danger-bg"
              onClick={() => {
                setHighlightPorts(true);
                setView("ide");
              }}
            >
              Fix ports
            </button>
          </div>
        ) : null}

        {view === "observe" ? (
          <p className="border-b border-border px-4 py-1.5 text-[11px] text-muted">
            OTLP/HTTP :{ports?.otlp.port ?? "—"}
            {ports && !ports.otlp.listening
              ? ports.otlp.busy
                ? " (busy)"
                : " (down)"
              : ""}{" "}
            · MCP :{ports?.mcp.port ?? "—"}
            {ports && !ports.mcp.listening
              ? ports.mcp.busy
                ? " (busy)"
                : " (down)"
              : ""}{" "}
            · {dbCount ?? "—"} span(s) · {traces.length} trace(s) shown
            {activeSqlWhere ? " · SQL filter active" : ""}
            {health?.pendingIngest
              ? ` · ${health.pendingIngest} ingest pending`
              : ""}
            {health?.lastIngestError
              ? ` · ingest error: ${health.lastIngestError}`
              : ""}
            {health?.lastPayloadError
              ? ` · payload error: ${health.lastPayloadError}`
              : ""}
          </p>
        ) : null}

        <SqlSearchPane
          open={sqlOpen}
          draft={sqlDraft}
          recent={sqlRecent}
          activeWhere={activeSqlWhere}
          onDraftChange={setSqlDraft}
          onRecentChange={setSqlRecent}
          onRun={(where) => {
            setActiveSqlWhere(where || null);
            setSqlOpen(false);
          }}
          onClear={() => {
            setSqlDraft("");
            setActiveSqlWhere(null);
          }}
          onClose={() => setSqlOpen(false)}
        />

        {error ? (
          <p className="border-b border-danger-border bg-danger-bg px-5 py-2 text-sm text-danger-fg">
            {error}
          </p>
        ) : null}

        {view === "memory" ? (
          <div
            id="panel-memory"
            role="tabpanel"
            aria-labelledby="tab-memory"
            className="min-h-0 flex-1"
          >
            <MemoryPanel />
          </div>
        ) : view === "ide" ? (
          <div
            id="panel-ide"
            role="tabpanel"
            aria-labelledby="tab-ide"
            className="min-h-0 flex-1"
          >
            <IdeConnectionPanel highlightPorts={highlightPorts} />
          </div>
        ) : view === "mocks" ? (
          <div
            id="panel-mocks"
            role="tabpanel"
            aria-labelledby="tab-mocks"
            className="min-h-0 flex-1"
          >
            <ToolMocksPanel
              prefill={mockPrefill}
              onPrefillConsumed={() => setMockPrefill(null)}
              onMocksChanged={refreshMocksBadge}
            />
          </div>
        ) : (
          <div
            id="panel-observe"
            role="tabpanel"
            aria-labelledby="tab-observe"
            className="flex min-h-0 flex-1 flex-col"
          >
            <TimelineHistogram
              buckets={buckets}
              collapsed={layout.timelineCollapsed}
              onToggleCollapsed={() =>
                persistLayout({
                  ...layout,
                  timelineCollapsed: !layout.timelineCollapsed,
                })
              }
              viewFromNs={viewFromNs}
              viewToNs={viewToNs}
              onViewChange={(from, to) => {
                setLiveEnabled(false);
                setViewFromNs(from);
                setViewToNs(to);
              }}
              selFromNs={selFromNs}
              selToNs={selToNs}
              onSelectionChange={(from, to) => {
                setLiveEnabled(false);
                setSelFromNs(from);
                setSelToNs(to);
              }}
              liveEnabled={liveEnabled}
            />

            <div
              className="flex min-h-0 flex-1"
              style={{
                display: "grid",
                gridTemplateColumns:
                  rightCol > 0
                    ? `${leftCol}px 6px minmax(0,1fr) 6px ${rightCol}px`
                    : `${leftCol}px 6px minmax(0,1fr)`,
              }}
            >
              <aside className="flex min-h-0 min-w-0 flex-col overflow-hidden bg-panel">
                {layout.leftCollapsed ? (
                  <button
                    type="button"
                    onClick={() =>
                      persistLayout({ ...layout, leftCollapsed: false })
                    }
                    className="flex h-full cursor-pointer flex-col items-center gap-2 px-1 py-3 text-[10px] text-muted transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
                    title="Expand traces"
                  >
                    <span className="text-sm">›</span>
                    <span className="writing-mode-vertical rotate-180 [writing-mode:vertical-rl]">
                      Traces ({traces.length})
                    </span>
                  </button>
                ) : (
                  <>
                    <div className="flex shrink-0 items-center justify-between border-b border-border px-2 py-1.5">
                      <h2 className="text-[10px] uppercase tracking-wider text-muted">
                        Traces
                      </h2>
                      <button
                        type="button"
                        onClick={() =>
                          persistLayout({ ...layout, leftCollapsed: true })
                        }
                        className="cursor-pointer rounded px-1.5 py-0.5 text-xs text-muted transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
                        title="Collapse traces"
                      >
                        ‹
                      </button>
                    </div>
                    <div className="shrink-0">
                      <TraceFiltersBar
                        filters={filters}
                        onChange={(next) => {
                          setFilters(next);
                          if (next.timeRange !== filters.timeRange) {
                            setSelFromNs(null);
                            setSelToNs(null);
                            if (next.timeRange !== "all") {
                              const { from, to } = boundedViewWindow(
                                next.timeRange,
                              );
                              setViewFromNs(from);
                              setViewToNs(to);
                            }
                          }
                        }}
                      />
                    </div>
                    <div className="min-h-0 flex-1 overflow-hidden">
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
                  </>
                )}
              </aside>

              <PanelResizeHandle
                onDrag={(dx) => {
                  persistLayout((prev) => {
                    if (prev.leftCollapsed) return prev;
                    return {
                      ...prev,
                      leftWidth: clamp(
                        prev.leftWidth + dx,
                        LEFT_MIN,
                        LEFT_MAX,
                      ),
                    };
                  });
                }}
              />

              <section className="flex min-h-0 min-w-0 flex-col">
                <div className="flex items-center justify-between border-b border-border px-3 py-2">
                  <h2 className="text-xs uppercase tracking-wider text-muted">
                    Waterfall
                  </h2>
                  <div className="flex min-w-0 items-center gap-2">
                    {selectedTrace ? (
                      <span className="truncate text-xs text-muted">
                        {selectedTrace.agentName ??
                          selectedTrace.serviceName ??
                          ""}
                      </span>
                    ) : null}
                    {selectedTraceId ? (
                      <button
                        type="button"
                        onClick={() => {
                          const next = !(selectedTrace?.manualFailed ?? false);
                          void invoke("set_trace_manual_failed", {
                            traceId: selectedTraceId,
                            failed: next,
                          })
                            .then(() => refreshTraces())
                            .catch((err) => setError(String(err)));
                        }}
                        className="cursor-pointer rounded border border-border-strong px-2 py-0.5 text-[11px] text-muted transition-colors duration-150 hover:border-border-hover hover:text-fg"
                        title="Mark or unmark this run as failed for IDE MCP"
                      >
                        {selectedTrace?.manualFailed
                          ? "Unmark failed"
                          : "Mark failed"}
                      </button>
                    ) : null}
                    {layout.rightCollapsed ? (
                      <button
                        type="button"
                        onClick={() =>
                          persistLayout({ ...layout, rightCollapsed: false })
                        }
                        className="cursor-pointer rounded border border-border-strong px-2 py-0.5 text-[11px] text-muted transition-colors duration-150 hover:border-border-hover hover:text-fg"
                      >
                        Show detail
                      </button>
                    ) : null}
                  </div>
                </div>
                <div className="min-h-0 flex-1">
                  <Waterfall
                    spans={spans}
                    selectedSpanId={selectedSpanId}
                    onSelectSpan={setSelectedSpanId}
                  />
                </div>
              </section>

              {rightCol > 0 ? (
                <>
                  <PanelResizeHandle
                    onDrag={(dx) => {
                      persistLayout((prev) => ({
                        ...prev,
                        rightWidth: clamp(
                          prev.rightWidth - dx,
                          RIGHT_MIN,
                          RIGHT_MAX,
                        ),
                      }));
                    }}
                  />
                  <section className="flex min-h-0 min-w-0 flex-col bg-panel">
                    <SpanDetail
                      detail={detail}
                      loading={detailLoading}
                      onClose={() =>
                        persistLayout({ ...layout, rightCollapsed: true })
                      }
                      onAddMock={(from: AddMockFromSpan) => {
                        setMockPrefill({
                          kind: from.kind,
                          name: from.name,
                          server: from.server,
                          matchArgsText: from.matchArgsText,
                          mode: "fixed",
                          resultText: from.resultText ?? '""',
                          startDirty: true,
                        });
                        setView("mocks");
                      }}
                    />
                  </section>
                </>
              ) : null}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

export default App;
