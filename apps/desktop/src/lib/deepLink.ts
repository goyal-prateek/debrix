import { isFailureId } from "./failureUi";
import { isBranchId, isOccurrenceId, type OccurrenceId } from "./branchIds";
import { parseTraceTimeWindow, type TraceTimeWindow } from "./traceFocus";
import type { BranchId } from "./types";
import type {
  FailureExperimentSection,
  FailureWorkspaceView,
} from "../app/router";

/** Debrix custom-scheme deep links, e.g. `debrix://trace/<trace_id>`. */

export type DebrixDeepLink =
  | ({ kind: "trace"; traceId: string } & Partial<TraceTimeWindow>)
  | {
      kind: "failure";
      failureId: string;
      failureView: FailureWorkspaceView;
      investigationOpen?: boolean;
      experimentSection?: FailureExperimentSection;
      branchId?: BranchId;
      occurrenceId?: OccurrenceId;
    }
  | { kind: "unknown"; raw: string };

const TRACE_ID_RE = /^[a-fA-F0-9]{16,64}$/;

type FailureLinkView = {
  view: FailureWorkspaceView;
  investigationOpen?: boolean;
  experimentSection?: FailureExperimentSection;
};

function failureView(url: URL): FailureLinkView {
  const requested = url.searchParams.get("view");
  if (requested === "verification") return { view: "verification" };
  if (requested === "audit") return { view: "audit" };
  if (requested === "branches") {
    return { view: "experiments", experimentSection: "branches" };
  }
  if (requested === "reproductions") {
    return { view: "experiments", experimentSection: "baseline" };
  }
  if (requested === "experiments") {
    const section = url.searchParams.get("section");
    return {
      view: "experiments",
      ...(section === "baseline" || section === "branches"
        ? { experimentSection: section }
        : {}),
    };
  }
  return {
    view: "evidence",
    ...(requested === "notebook" ||
    url.searchParams.get("investigation") === "open"
      ? { investigationOpen: true }
      : {}),
  };
}

function branchContext(
  url: URL,
  view: FailureWorkspaceView,
): { branchId?: BranchId; occurrenceId?: OccurrenceId } | null {
  const branchId = url.searchParams.get("branch_id");
  const occurrenceId = url.searchParams.get("occurrence_id");
  if (view !== "experiments" || (!branchId && !occurrenceId)) return {};
  if (!branchId || !isBranchId(branchId)) return null;
  if (occurrenceId && !isOccurrenceId(occurrenceId)) return null;
  return occurrenceId
    ? { branchId, occurrenceId: occurrenceId as OccurrenceId }
    : { branchId };
}

function failureLink(url: URL, failureId: string): DebrixDeepLink {
  const target = failureView(url);
  const context = branchContext(url, target.view);
  return context
    ? {
        kind: "failure",
        failureId,
        failureView: target.view,
        ...(target.investigationOpen ? { investigationOpen: true } : {}),
        ...(target.experimentSection
          ? { experimentSection: target.experimentSection }
          : {}),
        ...context,
      }
    : { kind: "unknown", raw: url.toString() };
}

/**
 * Parse a Debrix deep-link URL.
 *
 * Accepted forms:
 * - `debrix://trace/<trace_id>`
 * - `debrix:///trace/<trace_id>`
 * - `debrix://failure/<failure_id>`
 * - `debrix:///failure/<failure_id>`
 */
export function parseDebrixDeepLink(raw: string): DebrixDeepLink {
  const trimmed = raw.trim();
  try {
    const url = new URL(trimmed);
    if (url.protocol !== "debrix:") {
      return { kind: "unknown", raw: trimmed };
    }

    const host = url.hostname.toLowerCase();
    const segments = url.pathname
      .split("/")
      .map((s) => s.trim())
      .filter(Boolean);

    // debrix://trace/<id>  → host=trace, path=/<id>
    if (host === "trace" && segments.length >= 1) {
      const traceId = segments[0];
      if (TRACE_ID_RE.test(traceId)) {
        const window = parseTraceTimeWindow(
          url.searchParams.get("since"),
          url.searchParams.get("until"),
        );
        return {
          kind: "trace",
          traceId: traceId.toLowerCase(),
          ...(window ?? {}),
        };
      }
    }

    if (host === "failure" && segments.length >= 1) {
      const failureId = segments[0];
      if (isFailureId(failureId)) {
        return failureLink(url, failureId);
      }
    }

    // debrix:///trace/<id> → host empty, path=/trace/<id>
    if (
      (host === "" || host === "localhost") &&
      segments[0]?.toLowerCase() === "trace"
    ) {
      const traceId = segments[1];
      if (traceId && TRACE_ID_RE.test(traceId)) {
        const window = parseTraceTimeWindow(
          url.searchParams.get("since"),
          url.searchParams.get("until"),
        );
        return {
          kind: "trace",
          traceId: traceId.toLowerCase(),
          ...(window ?? {}),
        };
      }
    }

    if (
      (host === "" || host === "localhost") &&
      segments[0]?.toLowerCase() === "failure"
    ) {
      const failureId = segments[1];
      if (failureId && isFailureId(failureId)) {
        return failureLink(url, failureId);
      }
    }

    return { kind: "unknown", raw: trimmed };
  } catch {
    return { kind: "unknown", raw: trimmed };
  }
}

export function traceDeepLink(
  traceId: string,
  window?: TraceTimeWindow,
): string {
  const base = `debrix://trace/${traceId}`;
  if (!window) return base;
  const params = new URLSearchParams(window);
  return `${base}?${params}`;
}

export function failureDeepLink(
  failureId: string,
  view:
    | FailureWorkspaceView
    | "notebook"
    | "reproductions"
    | "branches" = "evidence",
  context?: {
    investigationOpen?: boolean;
    experimentSection?: FailureExperimentSection;
    branchId?: BranchId;
    occurrenceId?: OccurrenceId;
  },
): string {
  const base = `debrix://failure/${failureId}`;
  const canonicalView =
    view === "reproductions" || view === "branches" ? "experiments" : view;
  const investigationOpen =
    view === "notebook" || context?.investigationOpen === true;
  const experimentSection =
    view === "reproductions"
      ? "baseline"
      : view === "branches"
        ? "branches"
        : context?.experimentSection;
  if (canonicalView === "evidence" && !investigationOpen) {
    return base;
  }
  const params = new URLSearchParams({
    view: canonicalView === "notebook" ? "evidence" : canonicalView,
  });
  if (investigationOpen) params.set("investigation", "open");
  if (canonicalView === "experiments" && experimentSection) {
    params.set("section", experimentSection);
  }
  if (canonicalView === "experiments" && context?.branchId) {
    params.set("branch_id", context.branchId);
    if (context.occurrenceId) {
      params.set("occurrence_id", context.occurrenceId);
    }
  }
  return `${base}?${params}`;
}
