import { describe, expect, it } from "vitest";
import {
  initialViewWindow,
  resolveTimelineBounds,
  resolveTraceTimeFilter,
  timeRangeToFromNs,
  timeRangeToWindowMs,
} from "./time";

const NOW_MS = 1_700_000_000_000; // fixed clock for determinism

describe("timeRangeToWindowMs", () => {
  it("returns 15 minutes and 1 hour for presets", () => {
    expect(timeRangeToWindowMs("15m")).toBe(15 * 60 * 1000);
    expect(timeRangeToWindowMs("1h")).toBe(60 * 60 * 1000);
  });

  it("returns null for all (no invented short window)", () => {
    expect(timeRangeToWindowMs("all")).toBeNull();
  });
});

describe("timeRangeToFromNs", () => {
  it("computes from bound for 15m / 1h", () => {
    expect(timeRangeToFromNs("15m", NOW_MS)).toBe(
      (NOW_MS - 15 * 60 * 1000) * 1_000_000,
    );
    expect(timeRangeToFromNs("1h", NOW_MS)).toBe(
      (NOW_MS - 60 * 60 * 1000) * 1_000_000,
    );
  });

  it("returns null for all", () => {
    expect(timeRangeToFromNs("all", NOW_MS)).toBeNull();
  });
});

describe("initialViewWindow", () => {
  it("returns bounded window for 15m and 1h", () => {
    const w15 = initialViewWindow("15m", NOW_MS);
    expect(w15.to).toBe(NOW_MS * 1_000_000);
    expect(w15.from).toBe((NOW_MS - 15 * 60 * 1000) * 1_000_000);

    const w1h = initialViewWindow("1h", NOW_MS);
    expect(w1h.to).toBe(NOW_MS * 1_000_000);
    expect(w1h.from).toBe((NOW_MS - 60 * 60 * 1000) * 1_000_000);
  });

  it("returns null bounds for all (must not invent 5m)", () => {
    expect(initialViewWindow("all", NOW_MS)).toEqual({
      from: null,
      to: null,
    });
  });
});

describe("resolveTraceTimeFilter", () => {
  const viewFrom = 1000;
  const viewTo = 2000;

  it("uses brush selection when present", () => {
    expect(
      resolveTraceTimeFilter({
        timeRange: "all",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: 1500,
        selToNs: 1800,
      }),
    ).toEqual({ fromNs: 1500, toNs: 1800 });

    expect(
      resolveTraceTimeFilter({
        timeRange: "15m",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: 1500,
        selToNs: 1800,
      }),
    ).toEqual({ fromNs: 1500, toNs: 1800 });
  });

  it("returns unbounded null/null for all without brush", () => {
    expect(
      resolveTraceTimeFilter({
        timeRange: "all",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: null,
        selToNs: null,
      }),
    ).toEqual({ fromNs: null, toNs: null });
  });

  it("uses view window for 15m / 1h without brush", () => {
    expect(
      resolveTraceTimeFilter({
        timeRange: "15m",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: null,
        selToNs: null,
      }),
    ).toEqual({ fromNs: viewFrom, toNs: viewTo });

    expect(
      resolveTraceTimeFilter({
        timeRange: "1h",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: null,
        selToNs: null,
      }),
    ).toEqual({ fromNs: viewFrom, toNs: viewTo });
  });

  it("ignores partial brush (needs both ends)", () => {
    expect(
      resolveTraceTimeFilter({
        timeRange: "all",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: 1500,
        selToNs: null,
      }),
    ).toEqual({ fromNs: null, toNs: null });
  });
});

describe("resolveTimelineBounds", () => {
  it("matches resolveTraceTimeFilter for all", () => {
    expect(
      resolveTimelineBounds({
        timeRange: "all",
        viewFromNs: 1,
        viewToNs: 2,
        selFromNs: null,
        selToNs: null,
      }),
    ).toEqual({ fromNs: null, toNs: null });
  });
});
