import { describe, expect, it } from "vitest";
import { paneRelativeScrollTop } from "./paneScroll";

describe("pane-relative scrolling", () => {
  it("positions a target inside its pane without moving outer ancestors", () => {
    expect(
      paneRelativeScrollTop({
        containerScrollTop: 240,
        containerTop: 120,
        targetTop: 620,
      }),
    ).toBe(724);
  });

  it("clamps targets near the beginning of the pane", () => {
    expect(
      paneRelativeScrollTop({
        containerScrollTop: 4,
        containerTop: 120,
        targetTop: 124,
      }),
    ).toBe(0);
  });
});
