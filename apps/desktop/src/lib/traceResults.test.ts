import { describe, expect, it } from "vitest";
import { mergeLoadedTraces } from "./traceResults";
import type { TraceRow } from "./types";

function trace(traceId: string, spanCount = 1): TraceRow {
  return {
    traceId,
    spanCount,
    hasError: false,
  };
}

describe("mergeLoadedTraces", () => {
  it("retains traces that age out of a live rolling response", () => {
    const loaded = [trace("three"), trace("two"), trace("one")];
    const incoming = [trace("four"), trace("three")];

    expect(mergeLoadedTraces(loaded, incoming).map((row) => row.traceId)).toEqual(
      ["four", "three", "two", "one"],
    );
  });

  it("does not clear a loaded session when the rolling window becomes empty", () => {
    const loaded = [trace("three"), trace("two"), trace("one")];
    expect(mergeLoadedTraces(loaded, [])).toEqual(loaded);
  });

  it("uses the latest row for a trace without creating duplicates", () => {
    const merged = mergeLoadedTraces(
      [trace("two"), trace("one", 1)],
      [trace("one", 4)],
    );

    expect(merged).toHaveLength(2);
    expect(merged[0]).toMatchObject({ traceId: "one", spanCount: 4 });
    expect(merged[1].traceId).toBe("two");
  });

  it("returns the incoming order when no traces were loaded", () => {
    const incoming = [trace("newest"), trace("older")];
    expect(mergeLoadedTraces([], incoming)).toEqual(incoming);
  });
});
