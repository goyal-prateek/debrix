/** Debrix custom-scheme deep links, e.g. `debrix://trace/<trace_id>`. */

export type DebrixDeepLink =
  | { kind: "trace"; traceId: string }
  | { kind: "unknown"; raw: string };

const TRACE_ID_RE = /^[a-fA-F0-9]{16,64}$/;

/**
 * Parse a Debrix deep-link URL.
 *
 * Accepted forms:
 * - `debrix://trace/<trace_id>`
 * - `debrix:///trace/<trace_id>`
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
        return { kind: "trace", traceId: traceId.toLowerCase() };
      }
    }

    // debrix:///trace/<id> → host empty, path=/trace/<id>
    if ((host === "" || host === "localhost") && segments[0]?.toLowerCase() === "trace") {
      const traceId = segments[1];
      if (traceId && TRACE_ID_RE.test(traceId)) {
        return { kind: "trace", traceId: traceId.toLowerCase() };
      }
    }

    return { kind: "unknown", raw: trimmed };
  } catch {
    return { kind: "unknown", raw: trimmed };
  }
}

export function traceDeepLink(traceId: string): string {
  return `debrix://trace/${traceId}`;
}
