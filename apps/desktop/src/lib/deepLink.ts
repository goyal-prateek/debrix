import { isFailureId } from "./failureUi";
import { parseTraceTimeWindow, type TraceTimeWindow } from "./traceFocus";
import type { FailureWorkspaceView } from "../app/router";

/** Debrix custom-scheme deep links, e.g. `debrix://trace/<trace_id>`. */

export type DebrixDeepLink =
  | ({ kind: "trace"; traceId: string } & Partial<TraceTimeWindow>)
  | {
      kind: "failure";
      failureId: string;
      failureView: FailureWorkspaceView;
    }
  | { kind: "unknown"; raw: string };

const TRACE_ID_RE = /^[a-fA-F0-9]{16,64}$/;

function failureView(url: URL): FailureWorkspaceView {
  const requested = url.searchParams.get("view");
  return requested === "notebook" || requested === "reproductions"
    ? requested
    : "evidence";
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
        return { kind: "failure", failureId, failureView: failureView(url) };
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
        return { kind: "failure", failureId, failureView: failureView(url) };
      }
    }

    return { kind: "unknown", raw: trimmed };
  } catch {
    return { kind: "unknown", raw: trimmed };
  }
}

export function traceDeepLink(traceId: string, window?: TraceTimeWindow): string {
  const base = `debrix://trace/${traceId}`;
  if (!window) return base;
  const params = new URLSearchParams(window);
  return `${base}?${params}`;
}

export function failureDeepLink(
  failureId: string,
  view: FailureWorkspaceView = "evidence",
): string {
  const base = `debrix://failure/${failureId}`;
  return view === "notebook" || view === "reproductions"
    ? `${base}?view=${view}`
    : base;
}
