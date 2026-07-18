import { describe, expect, it } from "vitest";
import {
  formatTimeRangeLabel,
  initialViewWindow,
  resolveTimelineBounds,
  resolveTraceTimeFilter,
  timeRangeToFromNs,
  timeRangeToWindowMs,
} from "./time";

const NOW_MS = 1_700_000_000_000; // fixed clock for determinism

describe("timeRangeToWindowMs", () => {
  it("returns windows for relative presets", () => {
    expect(timeRangeToWindowMs("5m")).toBe(5 * 60 * 1000);
    expect(timeRangeToWindowMs("15m")).toBe(15 * 60 * 1000);
    expect(timeRangeToWindowMs("30m")).toBe(30 * 60 * 1000);
    expect(timeRangeToWindowMs("1h")).toBe(60 * 60 * 1000);
    expect(timeRangeToWindowMs("6h")).toBe(6 * 60 * 60 * 1000);
    expect(timeRangeToWindowMs("1d")).toBe(24 * 60 * 60 * 1000);
    expect(timeRangeToWindowMs("30d")).toBe(30 * 24 * 60 * 60 * 1000);
  });

  it("returns null for all and custom", () => {
    expect(timeRangeToWindowMs("all")).toBeNull();
    expect(timeRangeToWindowMs("custom")).toBeNull();
  });
});

describe("timeRangeToFromNs", () => {
  it("computes from bound for relative presets", () => {
    expect(timeRangeToFromNs("15m", NOW_MS)).toBe(
      (NOW_MS - 15 * 60 * 1000) * 1_000_000,
    );
    expect(timeRangeToFromNs("1h", NOW_MS)).toBe(
      (NOW_MS - 60 * 60 * 1000) * 1_000_000,
    );
  });

  it("returns null for all and custom", () => {
    expect(timeRangeToFromNs("all", NOW_MS)).toBeNull();
    expect(timeRangeToFromNs("custom", NOW_MS)).toBeNull();
  });
});

describe("initialViewWindow", () => {
  it("returns bounded window for relative presets", () => {
    const w15 = initialViewWindow("15m", NOW_MS);
    expect(w15.to).toBe(NOW_MS * 1_000_000);
    expect(w15.from).toBe((NOW_MS - 15 * 60 * 1000) * 1_000_000);

    const w1h = initialViewWindow("1h", NOW_MS);
    expect(w1h.to).toBe(NOW_MS * 1_000_000);
    expect(w1h.from).toBe((NOW_MS - 60 * 60 * 1000) * 1_000_000);
  });

  it("returns null bounds for all", () => {
    expect(initialViewWindow("all", NOW_MS)).toEqual({
      from: null,
      to: null,
    });
  });

  it("returns custom bounds for custom", () => {
    expect(initialViewWindow("custom", NOW_MS, 100, 200)).toEqual({
      from: 100,
      to: 200,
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

  it("uses custom absolute bounds without brush", () => {
    expect(
      resolveTraceTimeFilter({
        timeRange: "custom",
        viewFromNs: viewFrom,
        viewToNs: viewTo,
        selFromNs: null,
        selToNs: null,
        customFromNs: 300,
        customToNs: 400,
      }),
    ).toEqual({ fromNs: 300, toNs: 400 });
  });

  it("uses view window for relative presets without brush", () => {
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

describe("formatTimeRangeLabel", () => {
  it("labels relative presets and all", () => {
    expect(formatTimeRangeLabel("15m")).toBe("Last 15 minutes");
    expect(formatTimeRangeLabel("all")).toBe("All time");
  });

  it("labels custom without bounds", () => {
    expect(formatTimeRangeLabel("custom")).toBe("Custom range");
  });
});
