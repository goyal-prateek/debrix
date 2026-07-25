import { describe, expect, it } from "vitest";
import {
  DELETE_EVERYTHING_CONFIRMATION,
  memoryRetentionConfirmation,
  type MemoryPendingAction,
} from "./memoryRetention";

describe("Data & Capture retention confirmations", () => {
  it.each<MemoryPendingAction>([
    { kind: "truncate-agent", agentName: "research-agent" },
    { kind: "delete-agent", agentName: "research-agent" },
    { kind: "truncate-conversation", traceId: "trace-1" },
    {
      kind: "delete-conversation",
      traceId: "trace-1",
      deleteTrace: false,
    },
    {
      kind: "delete-conversation",
      traceId: "trace-1",
      deleteTrace: true,
    },
  ])("$kind discloses preserved Failure evidence", (pending) => {
    const copy = memoryRetentionConfirmation(pending);

    expect(copy.body).toContain(
      "promoted Failure snapshots and pinned evidence remain preserved",
    );
    expect(copy.body).not.toContain("Failure-to-Eval");
  });

  it("states the complete Delete Everything boundary", () => {
    expect(DELETE_EVERYTHING_CONFIRMATION).toContain(
      "Failures, notebooks, activity, reproduction history, traces, and conversation payloads",
    );
    expect(DELETE_EVERYTHING_CONFIRMATION).toContain(
      "Connection and mock settings are kept",
    );
  });
});
