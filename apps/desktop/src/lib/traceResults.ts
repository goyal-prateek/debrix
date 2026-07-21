import type { TraceRow } from "./types";

/**
 * Fold a live query response into the currently loaded Observe session.
 * Incoming rows win so running traces can update, while rows that have aged
 * out of the rolling query remain visible until the user changes the query.
 */
export function mergeLoadedTraces(
  loaded: TraceRow[],
  incoming: TraceRow[],
): TraceRow[] {
  const incomingIds = new Set(incoming.map((trace) => trace.traceId));
  return [
    ...incoming,
    ...loaded.filter((trace) => !incomingIds.has(trace.traceId)),
  ];
}
