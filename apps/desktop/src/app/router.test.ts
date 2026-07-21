import { describe, expect, it } from "vitest";
import { parseHashRoute, routeForView, routeToHash, routeToView } from "./router";

describe("hash routing", () => {
  it("parses all public routes", () => {
    expect(parseHashRoute("#/failures/failure-17")).toEqual({
      section: "failures",
      failureId: "failure-17",
    });
    expect(parseHashRoute("#/traces/AABBCCDD00112233")).toEqual({
      section: "traces",
      traceId: "aabbccdd00112233",
    });
    expect(parseHashRoute("#/tools/mocks")).toEqual({ section: "mocks" });
    expect(parseHashRoute("#/connections")).toEqual({
      section: "connections",
    });
    expect(parseHashRoute("#/settings/appearance")).toEqual({
      section: "settings",
      page: "appearance",
    });
    expect(parseHashRoute("#/settings/data")).toEqual({
      section: "settings",
      page: "data",
    });
  });

  it("falls back to traces for unknown paths", () => {
    expect(parseHashRoute("#/not-a-route")).toEqual({ section: "traces" });
    expect(parseHashRoute("")).toEqual({ section: "traces" });
  });

  it("round-trips detail routes", () => {
    expect(
      routeToHash({ section: "traces", traceId: "77a2460fdd6f9c2b" }),
    ).toBe("#/traces/77a2460fdd6f9c2b");
    expect(
      routeToHash({ section: "failures", failureId: "failure/with space" }),
    ).toBe("#/failures/failure%2Fwith%20space");
  });

  it("maps shipped views without changing their behavior", () => {
    expect(routeToView(routeForView("observe"))).toBe("observe");
    expect(routeToView(routeForView("mocks"))).toBe("mocks");
    expect(routeToView(routeForView("ide"))).toBe("ide");
    expect(routeToView(routeForView("appearance"))).toBe("appearance");
    expect(routeToView(routeForView("memory"))).toBe("memory");
  });
});
