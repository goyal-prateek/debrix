import { describe, expect, it } from "vitest";
import {
  parseHashRoute,
  routeForView,
  routeToHash,
  routeToView,
} from "./router";

describe("hash routing", () => {
  it("parses all public routes", () => {
    expect(
      parseHashRoute("#/failures/failure_01arz3ndektsv4rrffq69g5fav"),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "evidence",
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=notebook",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "evidence",
      investigationOpen: true,
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=reproductions",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "experiments",
      experimentSection: "baseline",
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=branches",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "experiments",
      experimentSection: "branches",
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=verification",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "verification",
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=audit",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "audit",
    });
    expect(parseHashRoute("#/traces/AABBCCDD00112233")).toEqual({
      section: "traces",
      traceId: "aabbccdd00112233",
    });
    expect(
      parseHashRoute(
        "#/traces/AABBCCDD00112233?since=2026-07-23T01%3A11%3A31.000Z&until=2026-07-23T02%3A11%3A31.000Z",
      ),
    ).toEqual({
      section: "traces",
      traceId: "aabbccdd00112233",
      since: "2026-07-23T01:11:31.000Z",
      until: "2026-07-23T02:11:31.000Z",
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
    expect(parseHashRoute("#/settings/privacy")).toEqual({
      section: "settings",
      page: "privacy",
    });
    expect(parseHashRoute("#/settings/support")).toEqual({
      section: "settings",
      page: "support",
    });
  });

  it("falls back to Failures for empty and unknown paths", () => {
    expect(parseHashRoute("#/not-a-route")).toEqual({ section: "failures" });
    expect(parseHashRoute("")).toEqual({ section: "failures" });
  });

  it("round-trips detail routes", () => {
    expect(
      routeToHash({
        section: "traces",
        traceId: "77a2460fdd6f9c2b",
        since: "2026-07-23T01:11:31.000Z",
        until: "2026-07-23T02:11:31.000Z",
      }),
    ).toBe(
      "#/traces/77a2460fdd6f9c2b?since=2026-07-23T01%3A11%3A31.000Z&until=2026-07-23T02%3A11%3A31.000Z",
    );
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "evidence",
        investigationOpen: true,
      }),
    ).toBe(
      "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=evidence&investigation=open",
    );
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "experiments",
        experimentSection: "baseline",
      }),
    ).toBe(
      "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=experiments&section=baseline",
    );
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "verification",
      }),
    ).toBe("#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=verification");
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "audit",
      }),
    ).toBe("#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=audit");
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "experiments",
        experimentSection: "branches",
        branchId: "branch_01arz3ndektsv4rrffq69g5fav",
        occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
      }),
    ).toBe(
      "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=experiments&section=branches&branch_id=branch_01arz3ndektsv4rrffq69g5fav&occurrence_id=occurrence_01arz3ndektsv4rrffq69g5fav",
    );
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=experiments&section=branches&branch_id=branch_01arz3ndektsv4rrffq69g5fav&occurrence_id=occurrence_01arz3ndektsv4rrffq69g5fav",
      ),
    ).toMatchObject({
      branchId: "branch_01arz3ndektsv4rrffq69g5fav",
      occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
    });
    expect(
      routeToHash({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "evidence",
      }),
    ).toBe("#/failures/failure_01arz3ndektsv4rrffq69g5fav");
  });

  it("maps shipped views without changing their behavior", () => {
    expect(routeToView(routeForView("failures"))).toBe("failures");
    expect(routeToView(routeForView("observe"))).toBe("observe");
    expect(routeToView(routeForView("mocks"))).toBe("mocks");
    expect(routeToView(routeForView("ide"))).toBe("ide");
    expect(routeToView(routeForView("appearance"))).toBe("appearance");
    expect(routeToView(routeForView("memory"))).toBe("memory");
    expect(routeToView(routeForView("privacy"))).toBe("privacy");
    expect(routeToView(routeForView("support"))).toBe("support");
    expect(
      routeToView({
        section: "failures",
        failureId: "failure_01arz3ndektsv4rrffq69g5fav",
        failureView: "evidence",
      }),
    ).toBe("failures");
  });

  it("falls back to Evidence for absent and unknown Failure views", () => {
    expect(
      parseHashRoute("#/failures/failure_01arz3ndektsv4rrffq69g5fav"),
    ).toMatchObject({ failureView: "evidence" });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=future",
      ),
    ).toMatchObject({ failureView: "evidence" });
  });

  it("ignores invalid or out-of-context controlled-branch targets", () => {
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=branches&branch_id=bad&occurrence_id=also-bad",
      ),
    ).toEqual({
      section: "failures",
      failureId: "failure_01arz3ndektsv4rrffq69g5fav",
      failureView: "experiments",
      experimentSection: "branches",
    });
    expect(
      parseHashRoute(
        "#/failures/failure_01arz3ndektsv4rrffq69g5fav?view=notebook&branch_id=branch_01arz3ndektsv4rrffq69g5fav",
      ),
    ).not.toHaveProperty("branchId");
  });

  it("ignores incomplete or invalid trace windows", () => {
    expect(
      parseHashRoute(
        "#/traces/aabbccdd00112233?since=not-a-time&until=2026-07-23T02%3A11%3A31.000Z",
      ),
    ).toEqual({ section: "traces", traceId: "aabbccdd00112233" });
    expect(
      parseHashRoute(
        "#/traces/aabbccdd00112233?since=2026-07-23T01%3A11%3A31.000Z",
      ),
    ).toEqual({ section: "traces", traceId: "aabbccdd00112233" });
  });
});
