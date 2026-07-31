import { describe, expect, it } from "vitest";
import { virtualRowWindow } from "./virtualRows";

describe("virtualRowWindow", () => {
  it("bounds rendered work at the beginning and middle of a large list", () => {
    expect(
      virtualRowWindow({
        total: 5_000,
        scrollTop: 0,
        viewportHeight: 360,
        rowHeight: 36,
        overscan: 8,
      }),
    ).toEqual({
      start: 0,
      end: 18,
      topSpacer: 0,
      bottomSpacer: 179_352,
    });

    const middle = virtualRowWindow({
      total: 5_000,
      scrollTop: 90_000,
      viewportHeight: 360,
      rowHeight: 36,
      overscan: 8,
    });
    expect(middle.end - middle.start).toBeLessThanOrEqual(26);
    expect(middle.topSpacer + middle.bottomSpacer).toBeGreaterThan(170_000);
  });

  it("clamps empty, negative, and final windows safely", () => {
    expect(
      virtualRowWindow({
        total: 0,
        scrollTop: -1,
        viewportHeight: 0,
        rowHeight: 36,
        overscan: 8,
      }),
    ).toEqual({ start: 0, end: 0, topSpacer: 0, bottomSpacer: 0 });

    const final = virtualRowWindow({
      total: 10,
      scrollTop: 10_000,
      viewportHeight: 72,
      rowHeight: 36,
      overscan: 2,
    });
    expect(final.end).toBe(10);
    expect(final.bottomSpacer).toBe(0);
  });
});
