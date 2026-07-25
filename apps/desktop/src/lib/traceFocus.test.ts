import { describe, expect, it } from "vitest";
import { traceFocusState, traceWindowAroundNs } from "./traceFocus";
import type { TraceFilters } from "./types";

describe("traceFocusState", () => {
  it("turns URL trace navigation into an exact paused custom-time query", () => {
    const filters: TraceFilters = {
      agentName: "research-agent",
      timeRange: "15m",
      failedOnly: true,
      customFromNs: null,
      customToNs: null,
    };

    expect(
      traceFocusState(" AABBCCDD00112233 ", filters, {
        since: "2026-07-23T01:11:31.000Z",
        until: "2026-07-23T02:11:31.000Z",
      }),
    ).toEqual({
      traceId: "aabbccdd00112233",
      whereClause: "trace_id = 'aabbccdd00112233'",
      liveEnabled: false,
      since: "2026-07-23T01:11:31.000Z",
      until: "2026-07-23T02:11:31.000Z",
      viewFromNs: Date.parse("2026-07-23T01:11:31.000Z") * 1_000_000,
      viewToNs: Date.parse("2026-07-23T02:11:31.000Z") * 1_000_000,
      filters: {
        agentName: "",
        timeRange: "custom",
        failedOnly: false,
        customFromNs: Date.parse("2026-07-23T01:11:31.000Z") * 1_000_000,
        customToNs: Date.parse("2026-07-23T02:11:31.000Z") * 1_000_000,
      },
    });
  });

  it("builds a one-hour window centered on the trace start", () => {
    const traceStartNs =
      Date.parse("2026-07-23T01:41:31.000Z") * 1_000_000;

    expect(traceWindowAroundNs(traceStartNs)).toEqual({
      since: "2026-07-23T01:11:31.000Z",
      until: "2026-07-23T02:11:31.000Z",
    });
  });

  it("quotes the trace ID as a single SQL literal", () => {
    expect(
      traceFocusState(
        "trace'id",
        {
          agentName: "",
          timeRange: "all",
          failedOnly: false,
          customFromNs: null,
          customToNs: null,
        },
        {
          since: "2026-07-23T01:11:31.000Z",
          until: "2026-07-23T02:11:31.000Z",
        },
      ).whereClause,
    ).toBe("trace_id = 'trace''id'");
  });
});
