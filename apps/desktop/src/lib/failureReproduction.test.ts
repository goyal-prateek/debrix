import { describe, expect, it } from "vitest";
import {
  awaitsResultIngestion,
  isActiveReproduction,
  mergeReproductionAttempts,
  reproductionStatusTone,
} from "./failureReproduction";
import type { FailureReproductionAttempt } from "./types";

function attempt(
  id: string,
  status: FailureReproductionAttempt["status"],
  createdAt = "2026-07-25T00:00:00.000Z",
): FailureReproductionAttempt {
  return {
    replaySessionId: id,
    failureId: "failure_01arz3ndektsv4rrffq69g5fav",
    sourceTraceId: "0123456789abcdef0123456789abcdef",
    sourceSnapshotId: "snapshot_1",
    sourceEvidenceDigest: "a".repeat(64),
    mode: "tools_only",
    status,
    consumed: 0,
    tapeLen: 1,
    llmPinned: 0,
    llmTotal: 0,
    resultTraceId: null,
    resultTraceAvailable: false,
    resultWasAvailable: false,
    resultTraceStartedAtNs: null,
    createdAt,
    startedAt: null,
    updatedAt: createdAt,
    completedAt: null,
    failureCode: null,
    failureMessage: null,
    statusComparison: null,
  };
}

describe("Failure reproduction presentation", () => {
  it("uses the locked semantic tones without verify teal", () => {
    expect(reproductionStatusTone("armed")).toBe("warning");
    expect(reproductionStatusTone("running")).toBe("live");
    expect(reproductionStatusTone("completed")).toBe("neutral");
    expect(reproductionStatusTone("cancelled")).toBe("neutral");
    expect(reproductionStatusTone("failed")).toBe("failed");
  });

  it("detects active and result-waiting attempts", () => {
    expect(isActiveReproduction(attempt("one", "armed"))).toBe(true);
    expect(isActiveReproduction(attempt("one", "completed"))).toBe(false);
    const waiting = {
      ...attempt("one", "completed"),
      resultTraceId: "0123456789abcdef0123456789abcdef",
    };
    expect(awaitsResultIngestion(waiting)).toBe(true);
    expect(
      awaitsResultIngestion({ ...waiting, resultTraceAvailable: true }),
    ).toBe(false);
    expect(
      awaitsResultIngestion({ ...waiting, resultWasAvailable: true }),
    ).toBe(false);
  });

  it("deduplicates and keeps newest-first history", () => {
    const older = attempt("old", "completed", "2026-07-24T00:00:00.000Z");
    const newer = attempt("new", "running", "2026-07-25T00:00:00.000Z");
    const updated = { ...newer, status: "completed" as const };
    expect(mergeReproductionAttempts([older, newer], [updated])).toEqual([
      updated,
      older,
    ]);
  });
});
