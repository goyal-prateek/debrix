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
import { TimeRangePicker } from "./components/TimeRangePicker";
import { TraceList } from "./components/TraceList";
import { TimelineHistogram } from "./components/TimelineHistogram";
import { Waterfall } from "./components/Waterfall";
import { SpanDetail } from "./components/SpanDetail";
import { AppSidebar } from "./components/AppSidebar";
import { AppearancePanel } from "./components/AppearancePanel";
import { InspectorDrawer } from "./components/InspectorDrawer";
import { MemoryPanel } from "./components/MemoryPanel";
import { IdeConnectionPanel } from "./components/IdeConnectionPanel";
import { ReplayArmModal } from "./components/ReplayArmModal";
import { PromoteFailureDialog } from "./components/PromoteFailureDialog";
import { FailureInbox } from "./components/FailureInbox";
import {
  ToolMocksPanel,
  type MockRule,
  type MockRulePrefill,
} from "./components/ToolMocksPanel";
import type { AddMockFromSpan } from "./components/SpanDetail";
import {
  routeForView,
  routeToView,
  useHashRoute,
  type AppView,
  type FailureWorkspaceView,
} from "./app/router";
import { viewForShortcutKey } from "./app/shortcuts";
import { parseDebrixDeepLink } from "./lib/deepLink";
import {
  coerceFailureServiceError,
  failureActionState,
  isFailureId,
  parseFailureSelection,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
  type FailureLookupStatus,
} from "./lib/failureUi";
import { useMediaQuery } from "./lib/useMediaQuery";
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
  isRelativeTimeRange,
  nowNs,
  resolveTimelineBounds,
  resolveTraceTimeFilter,
  timeRangeToWindowMs,
} from "./lib/time";
import { mergeLoadedTraces } from "./lib/traceResults";
import {
  traceFocusState,
  traceWindowAroundNs,
  type TraceTimeWindow,
} from "./lib/traceFocus";
import {
  parseReplayDiff,
  type AppSettings,
  type Failure,
  type FailureId,
  type HealthSnapshot,
  type PromoteTraceResult,
  type RelativeTimeRange,
  type ReplayMode,
  type ReplaySession,
  type ReplayTapeEntry,
  type SpanDetail as SpanDetailData,
  type SpanRow,
  type TimelineBucket,
  type TraceFilters,
  type TraceRow,
} from "./lib/types";
import { Button } from "./components/ui/Button";
import { StatusBanner } from "./components/ui/StatusBanner";
import {
  focusWorkspaceHeading,
  WORKSPACE_HEADING_ID,
} from "./lib/workspaceFocus";

const softBtnMuted =
  "cursor-pointer rounded border border-border px-2 py-0.5 text-[11px] text-muted-foreground transition-colors duration-150 hover:border-border-hover hover:text-fg disabled:cursor-not-allowed disabled:opacity-50";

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
  customFromNs: null,
  customToNs: null,
};

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

/** Bootstrap a numeric overview window for a relative preset. */
function boundedViewWindow(range: RelativeTimeRange): {
  from: number;
  to: number;
} {
  const { from, to } = initialViewWindow(range);
  return { from: from!, to: to! };
}

function App() {
  const { route, navigate } = useHashRoute();
  const view = routeToView(route);
  const failureLeaveGuardRef = useRef<(() => Promise<boolean>) | null>(null);
  const setView = useCallback(
    (next: AppView) => {
      const perform = () => navigate(routeForView(next));
      if (
        route.section === "failures" &&
        next !== "failures" &&
        failureLeaveGuardRef.current
      ) {
        void failureLeaveGuardRef.current().then((ready) => {
          if (ready) perform();
        });
      } else {
        perform();
      }
    },
    [navigate, route.section],
  );
  const navigateFailure = useCallback(
    (
      failureId?: FailureId,
      replace = false,
      failureView?: FailureWorkspaceView,
    ) => {
      navigate(
        failureId
          ? {
              section: "failures",
              failureId,
              failureView: failureView ?? "evidence",
            }
          : { section: "failures" },
        replace,
      );
    },
    [navigate],
  );
  const [mockPrefill, setMockPrefill] = useState<MockRulePrefill | null>(null);
  const [mocksBadge, setMocksBadge] = useState("OFF");
  const [replaySession, setReplaySession] = useState<ReplaySession | null>(
    null,
  );
  const [replayBanner, setReplayBanner] = useState<ReplaySession | null>(null);
  const [selectedHasReplayTape, setSelectedHasReplayTape] = useState(false);
  const [selectedHasLlmTape, setSelectedHasLlmTape] = useState(false);
  const [advancedReplayEnabled, setAdvancedReplayEnabled] = useState(true);
  const [replayArmOpen, setReplayArmOpen] = useState(false);
  const [replayLlmPreview, setReplayLlmPreview] = useState<ReplayTapeEntry[]>(
    [],
  );
  const [replayBusy, setReplayBusy] = useState(false);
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
  const [failureLookupStatus, setFailureLookupStatus] =
    useState<FailureLookupStatus>("idle");
  const [existingFailure, setExistingFailure] = useState<Failure | null>(null);
  const [failureLookupError, setFailureLookupError] =
    useState<FailureErrorPresentation | null>(null);
  const [promotionError, setPromotionError] =
    useState<FailureErrorPresentation | null>(null);
  const [promoteDialogOpen, setPromoteDialogOpen] = useState(false);
  const [promotionBusy, setPromotionBusy] = useState(false);

  useEffect(() => {
    // Tauri applies its bundled icon during the Ready event in development;
    // restore the persisted user choice once the webview has mounted.
    void invoke<AppSettings>("restore_app_icon").catch(() => undefined);
  }, []);

  useEffect(() => {
    if (view !== "ide") setHighlightPorts(false);
  }, [view]);

  const [liveEnabled, setLiveEnabled] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [sqlOpen, setSqlOpen] = useState(false);
  const [sqlDraft, setSqlDraft] = useState("");
  const [sqlRecent, setSqlRecent] = useState<string[]>(() => loadRecentSql());
  const [activeSqlWhere, setActiveSqlWhere] = useState<string | null>(null);
  const [traceResultRevision, setTraceResultRevision] = useState(0);
  const [buckets, setBuckets] = useState<TimelineBucket[]>([]);
  const initialView = boundedViewWindow("15m");
  const [viewFromNs, setViewFromNs] = useState(initialView.from);
  const [viewToNs, setViewToNs] = useState(initialView.to);
  const [selFromNs, setSelFromNs] = useState<number | null>(null);
  const [selToNs, setSelToNs] = useState<number | null>(null);
  const [layout, setLayout] = useState<PanelLayout>(() => loadPanelLayout());
  const narrowInspector = useMediaQuery("(max-width: 1180px)");

  const selectedTraceIdRef = useRef<string | null>(null);
  const selectedSpanIdRef = useRef<string | null>(null);
  /** One-shot pin so deep links / MCP select survive the next refresh. */
  const pendingSelectTraceIdRef = useRef<string | null>(null);
  const activeTraceWindowKeyRef = useRef<string | null>(null);
  const detailRequestIdRef = useRef(0);
  const traceRequestIdRef = useRef(0);
  const failureLookupRequestIdRef = useRef(0);
  const promotionBusyRef = useRef(false);
  /** User query revision; automatic Live window movement does not advance it. */
  const traceResultRevisionRef = useRef(traceResultRevision);
  const loadedTraceRevisionRef = useRef(-1);
  const tracesRef = useRef(traces);
  const layoutRef = useRef(layout);
  /** Latest preset — guards stale async timeline sync after All → relative. */
  const timeRangeRef = useRef(filters.timeRange);
  /** When true, All overview pan/zoom must not be reset to full data extent. */
  const overviewUserPinnedRef = useRef(false);
  const viewFromNsRef = useRef(viewFromNs);
  const viewToNsRef = useRef(viewToNs);

  selectedTraceIdRef.current = selectedTraceId;
  selectedSpanIdRef.current = selectedSpanId;
  traceResultRevisionRef.current = traceResultRevision;
  tracesRef.current = traces;
  layoutRef.current = layout;
  timeRangeRef.current = filters.timeRange;
  viewFromNsRef.current = viewFromNs;
  viewToNsRef.current = viewToNs;

  const invalidateTraceResults = useCallback(() => {
    const next = traceResultRevisionRef.current + 1;
    traceResultRevisionRef.current = next;
    setTraceResultRevision(next);
  }, []);

  const applyTimeRange = useCallback(
    (next: TraceFilters) => {
      invalidateTraceResults();
      overviewUserPinnedRef.current = false;
      setFilters(next);
      setSelFromNs(null);
      setSelToNs(null);
      if (isRelativeTimeRange(next.timeRange)) {
        const { from, to } = boundedViewWindow(next.timeRange);
        setViewFromNs(from);
        setViewToNs(to);
      } else if (
        next.timeRange === "custom" &&
        next.customFromNs != null &&
        next.customToNs != null
      ) {
        setViewFromNs(next.customFromNs);
        setViewToNs(next.customToNs);
      }
    },
    [invalidateTraceResults],
  );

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

  const loadExistingFailure = useCallback(async (traceId: string) => {
    const requestId = ++failureLookupRequestIdRef.current;
    setFailureLookupStatus("loading");
    setExistingFailure(null);
    setFailureLookupError(null);
    try {
      const failure = await invoke<Failure | null>("get_failure_for_trace", {
        traceId,
      });
      if (requestId !== failureLookupRequestIdRef.current) return;
      setExistingFailure(failure);
      setFailureLookupStatus("ready");
    } catch (value) {
      if (requestId !== failureLookupRequestIdRef.current) return;
      const structured = coerceFailureServiceError(value);
      setFailureLookupError(
        structured
          ? presentFailureError(structured)
          : presentUnknownFailureError(),
      );
      setFailureLookupStatus("error");
    }
  }, []);

  const selectTrace = useCallback(
    (
      traceId: string,
      opts?: {
        preserveFilters?: boolean;
        timeWindow?: TraceTimeWindow;
      },
    ) => {
      const tid = traceId.trim().toLowerCase();
      if (!tid) return;
      pendingSelectTraceIdRef.current = tid;
      selectedTraceIdRef.current = tid;
      setSelectedTraceId(tid);
      setSelectedSpanId(null);
      setDetail(null);

      const routeToWindow = (window: TraceTimeWindow, replace: boolean) => {
        activeTraceWindowKeyRef.current = `${window.since}|${window.until}`;
        navigate(
          {
            section: "traces",
            traceId: tid,
            since: window.since,
            until: window.until,
          },
          replace,
        );
      };

      const applyFocus = (window: TraceTimeWindow, replace: boolean) => {
        if (selectedTraceIdRef.current !== tid) return;
        const focus = traceFocusState(tid, DEFAULT_FILTERS, window);
        routeToWindow({ since: focus.since, until: focus.until }, replace);
        invalidateTraceResults();
        overviewUserPinnedRef.current = false;
        setLiveEnabled(focus.liveEnabled);
        setFilters(focus.filters);
        setViewFromNs(focus.viewFromNs);
        setViewToNs(focus.viewToNs);
        setSqlDraft(focus.whereClause);
        setActiveSqlWhere(focus.whereClause);
        setSqlOpen(false);
        setSelFromNs(null);
        setSelToNs(null);
      };

      const traceStartNs = tracesRef.current.find(
        (trace) => trace.traceId === tid,
      )?.startedAtNs;
      const knownWindow =
        opts?.timeWindow ??
        (traceStartNs != null && Number.isFinite(traceStartNs)
          ? traceWindowAroundNs(traceStartNs)
          : null);

      if (knownWindow) {
        if (opts?.preserveFilters) {
          routeToWindow(knownWindow, false);
        } else {
          applyFocus(knownWindow, false);
        }
      } else {
        activeTraceWindowKeyRef.current = null;
        navigate({ section: "traces", traceId: tid });
        if (!opts?.preserveFilters) setLiveEnabled(false);
        void invoke<SpanRow[]>("list_spans_for_trace", { traceId: tid })
          .then((rows) => {
            const starts = rows
              .map((row) => row.startTimeUnixNano)
              .filter((value) => Number.isFinite(value));
            if (starts.length === 0 || selectedTraceIdRef.current !== tid) {
              return;
            }
            const window = traceWindowAroundNs(Math.min(...starts));
            if (opts?.preserveFilters) {
              routeToWindow(window, true);
            } else {
              applyFocus(window, true);
            }
          })
          .catch(() => undefined);
      }

      if (opts?.preserveFilters) {
        void loadSpans(tid);
      }
    },
    [invalidateTraceResults, loadSpans, navigate],
  );

  useEffect(() => {
    if (route.section !== "traces" || !route.traceId) return;
    const routeWindow =
      route.since && route.until
        ? { since: route.since, until: route.until }
        : undefined;
    const routeWindowKey = routeWindow
      ? `${routeWindow.since}|${routeWindow.until}`
      : null;
    if (
      route.traceId !== selectedTraceIdRef.current ||
      routeWindowKey !== activeTraceWindowKeyRef.current
    ) {
      selectTrace(route.traceId, { timeWindow: routeWindow });
    }
  }, [route, selectTrace]);

  useEffect(() => {
    setPromoteDialogOpen(false);
    setPromotionError(null);
    if (!selectedTraceId) {
      failureLookupRequestIdRef.current += 1;
      setFailureLookupStatus("idle");
      setExistingFailure(null);
      setFailureLookupError(null);
      return;
    }
    void loadExistingFailure(selectedTraceId);
  }, [loadExistingFailure, selectedTraceId]);

  /** Open a result trace without resetting filters; extend custom end if needed. */
  const openResultRun = useCallback(
    async (traceId: string) => {
      const tid = traceId.trim().toLowerCase();
      if (!tid) return;
      if (
        filters.timeRange === "custom" &&
        filters.customFromNs != null &&
        filters.customToNs != null
      ) {
        try {
          const rows = await invoke<SpanRow[]>("list_spans_for_trace", {
            traceId: tid,
          });
          let endNs = 0;
          for (const s of rows) {
            if (s.endTimeUnixNano > endNs) endNs = s.endTimeUnixNano;
          }
          if (endNs > filters.customToNs) {
            applyTimeRange({
              ...filters,
              timeRange: "custom",
              customFromNs: filters.customFromNs,
              customToNs: endNs,
            });
          }
        } catch {
          /* still open the trace */
        }
      }
      selectTrace(tid, { preserveFilters: true });
    },
    [applyTimeRange, filters, selectTrace],
  );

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
        viewFromNs: viewFromNsRef.current,
        viewToNs: viewToNsRef.current,
        selFromNs,
        selToNs,
        customFromNs: filters.customFromNs,
        customToNs: filters.customToNs,
      });
      const rows = await invoke<TimelineBucket[]>("timeline_buckets", {
        fromNs,
        toNs,
        bucketCount: 60,
      });
      // Drop stale responses after the user changes the time preset.
      if (timeRangeRef.current !== requestedRange) return;
      setBuckets(rows);
      // For `all`, sync overview to data extent only until the user pans/zooms.
      if (
        timeRangeRef.current === "all" &&
        requestedRange === "all" &&
        !overviewUserPinnedRef.current &&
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
  }, [
    filters.timeRange,
    filters.customFromNs,
    filters.customToNs,
    selFromNs,
    selToNs,
    // Relative presets: view bounds are the query window. All/custom ignore view.
    isRelativeTimeRange(filters.timeRange) ? viewFromNs : 0,
    isRelativeTimeRange(filters.timeRange) ? viewToNs : 0,
  ]);

  const refreshTraces = useCallback(async () => {
    const requestId = ++traceRequestIdRef.current;
    const requestedRevision = traceResultRevision;
    const requestedRange = filters.timeRange;
    const { fromNs: filterFrom, toNs: filterTo } = resolveTraceTimeFilter({
      timeRange: requestedRange,
      viewFromNs: viewFromNsRef.current,
      viewToNs: viewToNsRef.current,
      selFromNs,
      selToNs,
      customFromNs: filters.customFromNs,
      customToNs: filters.customToNs,
    });
    setRefreshing(true);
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
      // Ignore stale fetches after a newer poll or user query change.
      if (
        requestId !== traceRequestIdRef.current ||
        requestedRevision !== traceResultRevisionRef.current ||
        timeRangeRef.current !== requestedRange
      ) {
        return;
      }

      const nextRows =
        loadedTraceRevisionRef.current === requestedRevision
          ? mergeLoadedTraces(tracesRef.current, rows)
          : rows;
      loadedTraceRevisionRef.current = requestedRevision;
      tracesRef.current = nextRows;
      setTraces(nextRows);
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
      } else if (nextRows.length > 0) {
        nextTraceId =
          prevTraceId && nextRows.some((t) => t.traceId === prevTraceId)
            ? prevTraceId
            : nextRows[0].traceId;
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
      if (
        requestId === traceRequestIdRef.current &&
        requestedRevision === traceResultRevisionRef.current &&
        timeRangeRef.current === requestedRange
      ) {
        setError(String(err));
      }
    } finally {
      if (requestId === traceRequestIdRef.current) {
        setRefreshing(false);
      }
    }
  }, [
    activeSqlWhere,
    filters.agentName,
    filters.failedOnly,
    filters.timeRange,
    filters.customFromNs,
    filters.customToNs,
    loadSpans,
    refreshTimeline,
    traceResultRevision,
    selFromNs,
    selToNs,
    isRelativeTimeRange(filters.timeRange) ? viewFromNs : 0,
    isRelativeTimeRange(filters.timeRange) ? viewToNs : 0,
  ]);

  const clearObserveFilters = useCallback(() => {
    invalidateTraceResults();
    overviewUserPinnedRef.current = false;
    setFilters(DEFAULT_FILTERS);
    setActiveSqlWhere(null);
    setSqlDraft("");
    setSelFromNs(null);
    setSelToNs(null);
    const { from, to } = boundedViewWindow("15m");
    setViewFromNs(from);
    setViewToNs(to);
  }, [invalidateTraceResults]);

  useEffect(() => {
    if (view === "observe") void refreshTraces();
  }, [refreshTraces, view]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    type SelectTracePayload =
      string | { traceId: string; since?: string; until?: string };
    void listen<SelectTracePayload>("select-trace", (event) => {
      const payload = event.payload;
      const tid = typeof payload === "string" ? payload : payload.traceId;
      if (!tid) return;
      const timeWindow =
        typeof payload !== "string" && payload.since && payload.until
          ? { since: payload.since, until: payload.until }
          : undefined;
      selectTrace(tid, { timeWindow });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [selectTrace]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<unknown>("select-failure", (event) => {
      const target = parseFailureSelection(event.payload);
      if (!target) return;
      const perform = () =>
        navigate(
          {
            section: "failures",
            failureId: target.failureId,
            failureView: target.failureView,
            investigationOpen: target.investigationOpen,
            experimentSection: target.experimentSection,
            branchId: target.branchId,
            occurrenceId: target.occurrenceId,
          },
          target.replace,
        );
      if (failureLeaveGuardRef.current) {
        void failureLeaveGuardRef.current().then((ready) => {
          if (ready) perform();
        });
      } else {
        perform();
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [navigate]);

  useEffect(() => {
    const applyUrls = (urls: string[]) => {
      for (const raw of urls) {
        const link = parseDebrixDeepLink(raw);
        if (link.kind === "trace") {
          const timeWindow =
            link.since && link.until
              ? { since: link.since, until: link.until }
              : undefined;
          selectTrace(link.traceId, { timeWindow });
          return;
        }
        if (link.kind === "failure") {
          const perform = () =>
            navigate({
              section: "failures",
              failureId: link.failureId,
              failureView: link.failureView,
              investigationOpen: link.investigationOpen,
              experimentSection: link.experimentSection,
              branchId: link.branchId,
              occurrenceId: link.occurrenceId,
            });
          if (failureLeaveGuardRef.current) {
            void failureLeaveGuardRef.current().then((ready) => {
              if (ready) perform();
            });
          } else {
            perform();
          }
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
  }, [navigate, selectTrace]);

  const confirmPromotion = useCallback(async () => {
    const traceId = selectedTraceIdRef.current;
    if (!traceId || promotionBusyRef.current) return;
    promotionBusyRef.current = true;
    setPromotionBusy(true);
    setPromotionError(null);
    try {
      const result = await invoke<PromoteTraceResult>("promote_trace", {
        traceId,
        markFailedIfNeeded: true,
      });
      setPromoteDialogOpen(false);
      if (selectedTraceIdRef.current === traceId) {
        setExistingFailure(result.failure);
        setFailureLookupStatus("ready");
        navigate({
          section: "failures",
          failureId: result.failure.id,
          failureView: "evidence",
        });
      }
      void refreshTraces();
    } catch (value) {
      if (selectedTraceIdRef.current !== traceId) return;
      const structured = coerceFailureServiceError(value);
      setPromotionError(
        structured
          ? presentFailureError(structured)
          : presentUnknownFailureError(),
      );
      setPromoteDialogOpen(false);
    } finally {
      promotionBusyRef.current = false;
      setPromotionBusy(false);
    }
  }, [navigate, refreshTraces]);

  const refreshMocksBadge = useCallback(async () => {
    try {
      const [settings, rules] = await Promise.all([
        invoke<AppSettings>("get_app_settings"),
        invoke<MockRule[]>("list_mock_rules"),
      ]);
      setMocksBadge(mocksBadgeFrom(settings.mocksEnabled ?? true, rules));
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

  const replaySessionRef = useRef<ReplaySession | null>(null);
  replaySessionRef.current = replaySession;

  const refreshReplaySession = useCallback(async () => {
    try {
      const active = await invoke<ReplaySession | null>(
        "get_active_replay_session",
      );
      if (active) {
        setReplaySession(active);
        return;
      }
      const prev = replaySessionRef.current;
      if (prev && (prev.status === "armed" || prev.status === "running")) {
        let done = await invoke<ReplaySession | null>("get_replay_session", {
          id: prev.id,
        });
        if (done?.status === "completed" && !done.failureId) {
          if (!done.resultTraceId) {
            done =
              (await invoke<ReplaySession | null>(
                "refresh_replay_session_result",
                { id: done.id },
              )) ?? done;
          }
          setReplayBanner(done);
          void refreshTraces();
        }
      }
      setReplaySession(null);
    } catch {
      /* ignore */
    }
  }, [refreshTraces]);

  useEffect(() => {
    void refreshReplaySession();
  }, [refreshReplaySession]);

  useEffect(() => {
    if (
      !replaySession ||
      (replaySession.status !== "armed" && replaySession.status !== "running")
    ) {
      return;
    }
    const id = window.setInterval(() => void refreshReplaySession(), 1_500);
    return () => window.clearInterval(id);
  }, [refreshReplaySession, replaySession?.id, replaySession?.status]);

  useEffect(() => {
    const onFocus = () => void refreshReplaySession();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshReplaySession]);

  // Result traces may land after the tape is exhausted — refresh the banner link.
  useEffect(() => {
    if (!replayBanner || replayBanner.resultTraceId) return;
    const id = window.setInterval(() => {
      void invoke<ReplaySession | null>("refresh_replay_session_result", {
        id: replayBanner.id,
      })
        .then((s) => {
          if (s?.resultTraceId) setReplayBanner(s);
        })
        .catch(() => undefined);
    }, 2000);
    return () => window.clearInterval(id);
  }, [replayBanner]);

  useEffect(() => {
    if (!selectedTraceId) {
      setSelectedHasReplayTape(false);
      setSelectedHasLlmTape(false);
      return;
    }
    let cancelled = false;
    void Promise.all([
      invoke<boolean>("trace_has_replay_tape", { traceId: selectedTraceId }),
      invoke<boolean>("trace_has_llm_replay_tape", {
        traceId: selectedTraceId,
      }).catch(() => false),
      invoke<AppSettings>("get_app_settings").catch(() => null),
    ])
      .then(([hasTools, hasLlm, settings]) => {
        if (cancelled) return;
        setSelectedHasReplayTape(hasTools);
        setSelectedHasLlmTape(hasLlm);
        if (settings) {
          setAdvancedReplayEnabled(settings.advancedReplayEnabled ?? true);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setSelectedHasReplayTape(false);
          setSelectedHasLlmTape(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [selectedTraceId, spans]);

  const loadLlmReplayPreview = useCallback(async () => {
    if (!selectedTraceId) return;
    setReplayBusy(true);
    try {
      const tape = await invoke<ReplayTapeEntry[]>("preview_replay_tape", {
        sourceTraceId: selectedTraceId,
        mode: "with_llm",
      });
      setReplayLlmPreview(tape.filter((e) => e.kind === "llm"));
    } catch (err) {
      setError(String(err));
      setReplayLlmPreview([]);
    } finally {
      setReplayBusy(false);
    }
  }, [selectedTraceId]);

  const confirmArmReplay = useCallback(
    async (mode: ReplayMode, llmEnabledSpanIds: string[] | null) => {
      if (!selectedTraceId) return;
      setReplayBusy(true);
      setError(null);
      try {
        const session = await invoke<ReplaySession>("start_replay_session", {
          sourceTraceId: selectedTraceId,
          mode,
          llmEnabledSpanIds,
        });
        setReplaySession(session);
        setReplayBanner(null);
        setReplayArmOpen(false);
        setReplayLlmPreview([]);
      } catch (err) {
        setError(String(err));
      } finally {
        setReplayBusy(false);
      }
    },
    [selectedTraceId],
  );

  const cancelReplay = useCallback(async () => {
    if (!replaySession || replaySession.failureId) return;
    setReplayBusy(true);
    try {
      await invoke("cancel_replay_session", { id: replaySession.id });
      setReplaySession(null);
    } catch (err) {
      setError(String(err));
    } finally {
      setReplayBusy(false);
    }
  }, [replaySession]);

  const refreshTracesRef = useRef(refreshTraces);
  refreshTracesRef.current = refreshTraces;

  // Live: slide overview to "now" for relative presets; all/custom just re-query.
  useEffect(() => {
    if (!liveEnabled || view !== "observe") return;
    if (filters.timeRange === "all" || filters.timeRange === "custom") {
      const id = window.setInterval(() => {
        void refreshTracesRef.current();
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
      const from = to - spanNs;
      viewFromNsRef.current = from;
      viewToNsRef.current = to;
      setViewFromNs(from);
      setViewToNs(to);
    };
    tick();
    const id = window.setInterval(tick, 2000);
    return () => window.clearInterval(id);
  }, [liveEnabled, view, filters.timeRange]);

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

      const shortcutView = viewForShortcutKey(e.key);
      if (
        !typing &&
        (e.metaKey || e.ctrlKey) &&
        !e.altKey &&
        !e.shiftKey &&
        shortcutView
      ) {
        e.preventDefault();
        setView(shortcutView);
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
  const failureAction = failureActionState(
    selectedTraceId != null,
    failureLookupStatus,
    existingFailure,
    promotionBusy,
  );
  const visibleFailureError = failureLookupError ?? promotionError;

  const leftCol = layout.leftCollapsed ? LEFT_RAIL : layout.leftWidth;
  const rightCol =
    layout.rightCollapsed || narrowInspector ? 0 : layout.rightWidth;

  const viewMeta =
    view === "failures"
      ? {
          title: "Failures",
          description:
            "Durable investigations, ownership, and recorded evidence.",
        }
      : view === "observe"
        ? {
            title: "Traces",
            description: "Run inbox, timing evidence, payloads, and replay.",
          }
        : view === "mocks"
          ? {
              title: "Tool Mocks",
              description:
                "Reusable deterministic responses for tools and MCP.",
            }
          : view === "ide"
            ? {
                title: "Connections",
                description: "SDK, OTLP, MCP, ports, health, and setup.",
              }
            : view === "appearance"
              ? {
                  title: "Appearance",
                  description: "Theme and color-scheme preferences.",
                }
              : {
                  title: "Data & Capture",
                  description: "Local payload storage and retention controls.",
                };

  return (
    <div className="relative flex h-full overflow-hidden">
      <a
        href={`#${WORKSPACE_HEADING_ID}`}
        onClick={(event) => {
          event.preventDefault();
          focusWorkspaceHeading(document);
        }}
        className="fixed top-3 left-1/2 z-[var(--z-toast)] -translate-x-1/2 -translate-y-20 rounded-md border border-ring bg-bg px-3 py-2 text-sm font-medium text-fg shadow-high transition-transform focus:translate-y-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-ring motion-reduce:transition-none"
      >
        Skip to workspace
      </a>
      <AppSidebar
        view={view}
        onViewChange={setView}
        payloadsBytes={health?.payloadsBytes ?? 0}
        mocksBadge={mocksBadge}
        otlpState={
          ports?.otlp.busy
            ? "busy"
            : ports?.otlp.listening
              ? "listening"
              : "down"
        }
        mcpState={
          ports?.mcp.busy ? "busy" : ports?.mcp.listening ? "listening" : "down"
        }
      />

      <main
        id="workspace-content"
        aria-labelledby={WORKSPACE_HEADING_ID}
        className="flex min-w-0 flex-1 flex-col overflow-hidden outline-none"
      >
        <header className="border-b border-border px-4 py-2.5">
          <div className="flex flex-wrap items-start gap-3">
            <div className="min-w-0">
              <h1
                id={WORKSPACE_HEADING_ID}
                tabIndex={-1}
                className="rounded-sm font-display text-base font-semibold tracking-tight text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
              >
                {viewMeta.title}
              </h1>
              <p className="mt-0.5 text-xs text-muted-foreground">
                {viewMeta.description}
              </p>
            </div>

            {view === "observe" ? (
              <div className="relative ml-auto flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2 sm:max-w-3xl">
                <SqlSearchTrigger
                  activeWhere={activeSqlWhere}
                  onOpen={() => setSqlOpen(true)}
                  onClearActive={() => {
                    invalidateTraceResults();
                    setSqlDraft("");
                    setActiveSqlWhere(null);
                  }}
                />
                <SqlSearchPane
                  open={sqlOpen}
                  draft={sqlDraft}
                  recent={sqlRecent}
                  activeWhere={activeSqlWhere}
                  onDraftChange={setSqlDraft}
                  onRecentChange={setSqlRecent}
                  onRun={(where) => {
                    invalidateTraceResults();
                    setActiveSqlWhere(where || null);
                    setSqlOpen(false);
                  }}
                  onClear={() => {
                    invalidateTraceResults();
                    setSqlDraft("");
                    setActiveSqlWhere(null);
                  }}
                  onClose={() => setSqlOpen(false)}
                />
                <TimeRangePicker
                  filters={filters}
                  viewFromNs={viewFromNs}
                  viewToNs={viewToNs}
                  onApply={applyTimeRange}
                />
                <span
                  className={
                    ports?.otlp.busy
                      ? "shrink-0 rounded-full bg-danger-bg px-2.5 py-1 text-xs text-danger-fg"
                      : ports?.otlp.listening
                        ? "shrink-0 rounded-full bg-accent/20 px-2.5 py-1 text-xs text-fg"
                        : "shrink-0 rounded-full bg-danger-bg px-2.5 py-1 text-xs text-danger-fg"
                  }
                >
                  {ports?.otlp.busy
                    ? "OTLP busy"
                    : ports?.otlp.listening
                      ? "OTLP listening"
                      : "OTLP down"}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setLiveEnabled((v) => {
                      const next = !v;
                      if (next) {
                        invalidateTraceResults();
                        overviewUserPinnedRef.current = false;
                        setSelFromNs(null);
                        setSelToNs(null);
                        if (isRelativeTimeRange(filters.timeRange)) {
                          const { from, to } = boundedViewWindow(
                            filters.timeRange,
                          );
                          setViewFromNs(from);
                          setViewToNs(to);
                        } else if (
                          filters.timeRange === "custom" &&
                          filters.customFromNs != null &&
                          filters.customToNs != null
                        ) {
                          setViewFromNs(filters.customFromNs);
                          setViewToNs(filters.customToNs);
                        }
                      }
                      return next;
                    });
                  }}
                  className={
                    liveEnabled
                      ? "inline-flex shrink-0 cursor-pointer items-center gap-2 rounded border border-live/40 bg-live/10 px-2.5 py-1.5 text-sm text-live transition-colors duration-150"
                      : "inline-flex shrink-0 cursor-pointer items-center gap-2 rounded border border-border-strong px-2.5 py-1.5 text-sm text-muted-foreground transition-colors duration-150 hover:border-border-hover"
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
                      <span className="inline-block h-0 w-0 border-y-[5px] border-l-8 border-y-transparent border-l-fg" />
                      Paused
                    </>
                  )}
                </button>
              </div>
            ) : null}
          </div>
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

        {view === "observe" &&
        (health?.lastIngestError || health?.lastPayloadError) ? (
          <p
            role="alert"
            className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
          >
            {health.lastIngestError
              ? `Ingest error: ${health.lastIngestError}`
              : null}
            {health.lastIngestError && health.lastPayloadError ? " · " : null}
            {health.lastPayloadError
              ? `Payload error: ${health.lastPayloadError}`
              : null}
            {health.pendingIngest
              ? ` · ${health.pendingIngest} ingest pending`
              : null}
          </p>
        ) : null}

        {error ? (
          <p
            role="alert"
            className="border-b border-danger-border bg-danger-bg px-4 py-2 text-sm text-danger-fg"
          >
            {error}
          </p>
        ) : null}

        {view === "failures" ? (
          <FailureInbox
            failureId={
              route.section === "failures" ? route.failureId : undefined
            }
            failureView={
              route.section === "failures"
                ? (route.failureView ?? "evidence")
                : "evidence"
            }
            branchId={
              route.section === "failures" ? route.branchId : undefined
            }
            investigationOpen={
              route.section === "failures"
                ? route.investigationOpen
                : undefined
            }
            experimentSection={
              route.section === "failures"
                ? route.experimentSection
                : undefined
            }
            occurrenceId={
              route.section === "failures" ? route.occurrenceId : undefined
            }
            onNavigateFailure={navigateFailure}
            onOpenTrace={(traceId, startedAtNs) =>
              selectTrace(
                traceId,
                startedAtNs == null
                  ? undefined
                  : { timeWindow: traceWindowAroundNs(startedAtNs) },
              )
            }
            onOpenTraces={() => setView("observe")}
            onRegisterLeaveGuard={(guard) => {
              failureLeaveGuardRef.current = guard;
            }}
            activeReplay={replaySession}
            onReplayStateChanged={refreshReplaySession}
          />
        ) : view === "appearance" ? (
          <section
            id="panel-appearance"
            aria-label="Appearance settings"
            className="min-h-0 flex-1"
          >
            <AppearancePanel />
          </section>
        ) : view === "memory" ? (
          <div
            id="panel-memory"
            role="region"
            aria-label="Data and capture settings"
            className="min-h-0 flex-1"
          >
            <MemoryPanel />
          </div>
        ) : view === "ide" ? (
          <div
            id="panel-ide"
            role="region"
            aria-label="Connections"
            className="min-h-0 flex-1"
          >
            <IdeConnectionPanel
              highlightPorts={highlightPorts}
              onHighlightConsumed={() => setHighlightPorts(false)}
            />
          </div>
        ) : view === "mocks" ? (
          <div
            id="panel-mocks"
            role="region"
            aria-label="Tool mocks"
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
            role="region"
            aria-label="Traces"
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
                invalidateTraceResults();
                setLiveEnabled(false);
                overviewUserPinnedRef.current = true;
                setViewFromNs(from);
                setViewToNs(to);
              }}
              selFromNs={selFromNs}
              selToNs={selToNs}
              onSelectionChange={(from, to) => {
                invalidateTraceResults();
                setLiveEnabled(false);
                setSelFromNs(from);
                setSelToNs(to);
              }}
              liveEnabled={liveEnabled}
              onClearSelection={() => {
                invalidateTraceResults();
                setSelFromNs(null);
                setSelToNs(null);
              }}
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
                    className="flex h-full cursor-pointer flex-col items-center gap-2 px-1 py-3 text-[10px] text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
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
                      <h2 className="text-[10px] uppercase tracking-wider text-muted-foreground">
                        Traces ({traces.length})
                        {dbCount != null ? (
                          <span className="ml-1 font-normal normal-case tracking-normal text-muted-foreground">
                            · {dbCount} spans
                          </span>
                        ) : null}
                      </h2>
                      <button
                        type="button"
                        onClick={() =>
                          persistLayout({ ...layout, leftCollapsed: true })
                        }
                        className="cursor-pointer rounded px-1.5 py-0.5 text-xs text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-fg"
                        title="Collapse traces"
                      >
                        ‹
                      </button>
                    </div>
                    <div className="shrink-0">
                      <TraceFiltersBar
                        filters={filters}
                        onChange={(next) => {
                          invalidateTraceResults();
                          setFilters(next);
                        }}
                      />
                    </div>
                    <div className="min-h-0 flex-1 overflow-hidden">
                      <TraceList
                        traces={traces}
                        selectedTraceId={selectedTraceId}
                        virgin={dbCount === 0}
                        hasActiveFilters={
                          filters.agentName.trim() !== "" ||
                          filters.failedOnly ||
                          activeSqlWhere != null
                        }
                        otlpPort={ports?.otlp.port}
                        busy={refreshing}
                        onOpenIde={() => setView("ide")}
                        onClearFilters={clearObserveFilters}
                        onSelect={(id) =>
                          selectTrace(id, { preserveFilters: true })
                        }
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
                      leftWidth: clamp(prev.leftWidth + dx, LEFT_MIN, LEFT_MAX),
                    };
                  });
                }}
              />

              <section className="flex min-h-0 min-w-0 flex-col">
                <div className="flex items-center justify-between gap-2 border-b border-border px-3 py-2">
                  <div className="min-w-0">
                    <h2 className="text-[10px] uppercase tracking-wider text-muted-foreground">
                      Waterfall
                    </h2>
                    {selectedTrace ? (
                      <p className="truncate text-sm text-fg">
                        {selectedTrace.agentName ??
                          selectedTrace.serviceName ??
                          "trace"}
                      </p>
                    ) : (
                      <p className="text-sm text-muted-foreground">
                        No trace selected
                      </p>
                    )}
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    {failureAction.kind !== "hidden" ? (
                      <Button
                        size="sm"
                        variant={
                          failureAction.kind === "promote"
                            ? "primary"
                            : "secondary"
                        }
                        disabled={failureAction.disabled}
                        onClick={() => {
                          if (
                            failureAction.kind === "retry" &&
                            selectedTraceId
                          ) {
                            void loadExistingFailure(selectedTraceId);
                          } else if (
                            failureAction.kind === "open" &&
                            existingFailure
                          ) {
                            navigate({
                              section: "failures",
                              failureId: existingFailure.id,
                            });
                          } else if (failureAction.kind === "promote") {
                            setPromotionError(null);
                            setPromoteDialogOpen(true);
                          }
                        }}
                      >
                        {failureAction.label}
                      </Button>
                    ) : null}
                    {replaySession ? (
                      <>
                        <span
                          className="max-w-[220px] truncate rounded border border-kind-tool/40 bg-kind-tool/10 px-2 py-0.5 text-[11px] text-fg"
                          title="Deterministic Replay session"
                        >
                          {replaySession.status === "armed"
                            ? "Replay armed · re-run agent"
                            : `Replay running · ${replaySession.consumed}/${replaySession.tapeLen}`}
                          {replaySession.mode === "with_llm" &&
                          (replaySession.llmTotal ?? 0) > 0
                            ? ` · LLM ${replaySession.llmPinned ?? 0}/${replaySession.llmTotal}`
                            : ""}
                        </span>
                        {replaySession.failureId &&
                        isFailureId(replaySession.failureId) ? (
                          <button
                            type="button"
                            onClick={() =>
                              navigate({
                                section: "failures",
                                failureId: replaySession.failureId as FailureId,
                                failureView: "experiments",
                                experimentSection: "baseline",
                              })
                            }
                            className={softBtnMuted}
                          >
                            Open Failure
                          </button>
                        ) : (
                          <button
                            type="button"
                            disabled={replayBusy}
                            onClick={() => void cancelReplay()}
                            className={softBtnMuted}
                            title="Cancel active replay session"
                          >
                            Cancel
                          </button>
                        )}
                      </>
                    ) : selectedTraceId ? (
                      <button
                        type="button"
                        disabled={replayBusy || !selectedHasReplayTape}
                        onClick={() => setReplayArmOpen(true)}
                        className={softBtnMuted}
                        title={
                          selectedHasReplayTape
                            ? "Arm Deterministic Replay for the next agent run"
                            : "No recorded tool/MCP outputs on this trace"
                        }
                      >
                        Replay
                      </button>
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
                        className={softBtnMuted}
                        title="Mark or unmark this run as failed for IDE MCP"
                      >
                        {selectedTrace?.manualFailed
                          ? "Clear failed mark"
                          : "Mark as failed"}
                      </button>
                    ) : null}
                    {layout.rightCollapsed ? (
                      <button
                        type="button"
                        onClick={() =>
                          persistLayout({ ...layout, rightCollapsed: false })
                        }
                        className={softBtnMuted}
                      >
                        Show detail
                      </button>
                    ) : null}
                  </div>
                </div>
                {visibleFailureError ? (
                  <StatusBanner
                    tone="failure"
                    className="flex items-center gap-3 border-x-0 border-t-0"
                    aria-live="polite"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="font-medium">
                        {visibleFailureError.title}
                      </span>
                      <span className="ml-1 text-xs">
                        {visibleFailureError.message}
                      </span>
                    </span>
                    {failureLookupError && selectedTraceId ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() =>
                          void loadExistingFailure(selectedTraceId)
                        }
                      >
                        Retry check
                      </Button>
                    ) : promotionError?.retryable ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => setPromoteDialogOpen(true)}
                      >
                        Retry promotion
                      </Button>
                    ) : null}
                  </StatusBanner>
                ) : null}
                {replayBanner ? (
                  <div className="flex items-center justify-between gap-2 border-b border-kind-tool/30 bg-kind-tool/10 px-3 py-1.5 text-xs text-fg">
                    <span className="min-w-0 truncate">
                      Replay complete
                      {parseReplayDiff(replayBanner.diffJson)?.summary
                        ? ` · ${parseReplayDiff(replayBanner.diffJson)?.summary}`
                        : ""}
                    </span>
                    <div className="flex shrink-0 items-center gap-2">
                      {replayBanner.resultTraceId ? (
                        <button
                          type="button"
                          onClick={() => {
                            const tid = replayBanner.resultTraceId;
                            if (tid) void openResultRun(tid);
                            setReplayBanner(null);
                          }}
                          className={softBtnMuted}
                        >
                          Open result run
                        </button>
                      ) : null}
                      <button
                        type="button"
                        onClick={() => setReplayBanner(null)}
                        className={softBtnMuted}
                      >
                        Dismiss
                      </button>
                    </div>
                  </div>
                ) : null}
                <div className="min-h-0 flex-1">
                  <Waterfall
                    spans={spans}
                    selectedSpanId={selectedSpanId}
                    onSelectSpan={setSelectedSpanId}
                    hasSelectedTrace={Boolean(selectedTraceId)}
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
      </main>
      <PromoteFailureDialog
        open={promoteDialogOpen}
        busy={promotionBusy}
        marksTraceFailed={
          selectedTrace?.hasError !== true &&
          selectedTrace?.manualFailed !== true
        }
        onCancel={() => {
          if (!promotionBusy) setPromoteDialogOpen(false);
        }}
        onContinue={() => void confirmPromotion()}
      />
      <ReplayArmModal
        open={replayArmOpen}
        hasLlmTape={selectedHasLlmTape}
        advancedReplayEnabled={advancedReplayEnabled}
        loading={replayBusy}
        llmEntries={replayLlmPreview}
        onClose={() => {
          setReplayArmOpen(false);
          setReplayLlmPreview([]);
        }}
        onConfirm={(mode, ids) => void confirmArmReplay(mode, ids)}
        onLoadLlmPreview={loadLlmReplayPreview}
      />
      <InspectorDrawer
        open={
          view === "observe" &&
          narrowInspector &&
          !layout.rightCollapsed &&
          selectedSpanId != null
        }
        detail={detail}
        loading={detailLoading}
        onClose={() => persistLayout({ ...layout, rightCollapsed: true })}
        onAddMock={(from: AddMockFromSpan) => {
          setMockPrefill({
            kind: from.kind,
            name: from.name,
            server: from.server,
            matchArgsText: from.matchArgsText,
            mode: "fixed",
            resultText: from.resultText ?? '\"\"',
            startDirty: true,
          });
          setView("mocks");
        }}
      />
    </div>
  );
}

export default App;
