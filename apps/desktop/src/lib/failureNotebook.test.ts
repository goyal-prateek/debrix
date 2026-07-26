import { describe, expect, it } from "vitest";
import {
  activitySummary,
  allowedFailureStatuses,
  createSerializedAutosaveQueue,
  mergeNotebookMutation,
  shouldCloseArtifactDraftAfterSave,
  sortArtifactsNewestFirst,
} from "./failureNotebook";
import type {
  FailureActivityRevision,
  FailureDetail,
  FailureMutationResult,
  FailureNote,
} from "./types";

const FAILURE_ID = "failure_01arz3ndektsv4rrffq69g5fav";

function note(id: string, createdAt: string): FailureNote {
  return {
    id,
    failureId: FAILURE_ID,
    body: id,
    version: 1,
    createdAt,
    updatedAt: createdAt,
  };
}

function detail(): FailureDetail {
  return {
    failure: {
      id: FAILURE_ID,
      displayNumber: 42,
      title: "Broken checkout",
      status: "investigating",
      ownerLabel: null,
      version: 1,
      createdAt: "2026-07-25T00:00:00.000Z",
      updatedAt: "2026-07-25T00:00:00.000Z",
      lastActivityAt: "2026-07-25T00:00:00.000Z",
      outcomeContractState: "not_defined",
    },
    snapshot: {
      summary: {
        id: "snapshot_1",
        sourceTraceId: "0123456789abcdef",
        schemaVersion: 1,
        capturedAt: "2026-07-25T00:00:00.000Z",
        completeness: "complete",
        partialReasons: [],
        digestSha256: "a".repeat(64),
        spanCount: 0,
        attributeCount: 0,
        eventCount: 0,
        payloadCount: 0,
      },
      trace: {
        traceId: "0123456789abcdef",
        serviceName: null,
        agentName: null,
        startedAtNs: null,
        endedAtNs: null,
        reportedSpanCount: 0,
        hasOtelError: true,
        manualFailed: false,
      },
      spans: [],
      payloadPins: [],
    },
    traceLinks: [],
    notes: [],
    hypotheses: [],
    experimentPlans: [],
    reproductions: [],
    activity: [
      {
        id: "activity_1",
        failureId: FAILURE_ID,
        sequence: 1,
        eventKind: "failure_created",
        subjectType: "failure",
        subjectId: FAILURE_ID,
        before: null,
        after: null,
        actor: { kind: "desktop_user", label: "Desktop user" },
        occurredAt: "2026-07-25T00:00:00.000Z",
      },
    ],
  };
}

describe("Failure notebook helpers", () => {
  it("keeps artifact drafts open after background saves", () => {
    expect(
      shouldCloseArtifactDraftAfterSave({
        trigger: "autosave",
        hasPersistedArtifact: true,
        hasText: true,
      }),
    ).toBe(false);
    expect(
      shouldCloseArtifactDraftAfterSave({
        trigger: "blur",
        hasPersistedArtifact: true,
        hasText: true,
      }),
    ).toBe(false);
    expect(
      shouldCloseArtifactDraftAfterSave({
        trigger: "flush",
        hasPersistedArtifact: true,
        hasText: true,
      }),
    ).toBe(false);
  });

  it("closes an artifact draft only when finished or abandoned blank", () => {
    expect(
      shouldCloseArtifactDraftAfterSave({
        trigger: "finish",
        hasPersistedArtifact: true,
        hasText: true,
      }),
    ).toBe(true);
    expect(
      shouldCloseArtifactDraftAfterSave({
        trigger: "blur",
        hasPersistedArtifact: false,
        hasText: false,
      }),
    ).toBe(true);
  });

  it("sorts artifacts by createdAt and stable id without edit reordering", () => {
    expect(
      sortArtifactsNewestFirst([
        note("note_b", "2026-07-25T01:00:00.000Z"),
        note("note_c", "2026-07-25T01:00:00.000Z"),
        note("note_a", "2026-07-25T02:00:00.000Z"),
      ]).map((item) => item.id),
    ).toEqual(["note_a", "note_c", "note_b"]);
  });

  it("keeps Fixed verification-owned while allowing explicit reopen", () => {
    expect(allowedFailureStatuses("investigating")).toEqual([
      "investigating",
      "paused",
      "dismissed",
    ]);
    expect(allowedFailureStatuses("paused")).toEqual([
      "paused",
      "investigating",
      "dismissed",
    ]);
    expect(allowedFailureStatuses("dismissed")).toEqual([
      "dismissed",
      "investigating",
    ]);
    expect(allowedFailureStatuses("fixed")).toEqual([
      "fixed",
      "investigating",
    ]);
  });

  it("merges exact revisions and requests a reload for sequence gaps", () => {
    const created = note("note_a", "2026-07-25T01:00:00.000Z");
    const activity: FailureActivityRevision = {
      id: "activity_2",
      failureId: FAILURE_ID,
      sequence: 2,
      eventKind: "note_created",
      subjectType: "note",
      subjectId: created.id,
      before: null,
      after: created,
      actor: { kind: "desktop_user", label: "Desktop user" },
      occurredAt: "2026-07-25T01:00:00.000Z",
    };
    const result: FailureMutationResult<FailureNote> = {
      value: created,
      activity,
    };
    const merged = mergeNotebookMutation(detail(), "notes", result);
    expect(merged.kind).toBe("merged");
    if (merged.kind === "merged") {
      expect(merged.detail.notes).toEqual([created]);
      expect(merged.detail.activity[0]).toEqual(activity);
      expect(merged.detail.failure.lastActivityAt).toBe(activity.occurredAt);
    }

    const gap = mergeNotebookMutation(detail(), "notes", {
      value: created,
      activity: { ...activity, sequence: 3 },
    });
    expect(gap).toEqual({ kind: "reload" });
  });

  it("summarizes known and future activity safely", () => {
    const base = detail().activity[0];
    expect(activitySummary(base)).toBe("Created the Failure");
    expect(
      activitySummary({
        ...base,
        eventKind: "hypothesis_updated",
        subjectType: "hypothesis",
      }),
    ).toBe("Edited a hypothesis");
    expect(
      activitySummary({
        ...base,
        eventKind: "reproduction_completed",
        subjectType: "reproduction",
      }),
    ).toBe("Completed the reproduction tape");
    expect(activitySummary({ ...base, eventKind: "future_event" })).toBe(
      "Updated failure",
    );
  });

  it("serializes saves and continues after a failed request", async () => {
    const queue = createSerializedAutosaveQueue();
    const order: string[] = [];
    let releaseFirst: (() => void) | undefined;
    const first = queue.enqueue(
      () =>
        new Promise<void>((resolve) => {
          order.push("first:start");
          releaseFirst = () => {
            order.push("first:end");
            resolve();
          };
        }),
    );
    const second = queue.enqueue(async () => {
      order.push("second");
      throw new Error("retryable");
    });
    const third = queue.enqueue(async () => {
      order.push("third");
      return true;
    });

    await Promise.resolve();
    expect(order).toEqual(["first:start"]);
    releaseFirst?.();
    await first;
    await expect(second).rejects.toThrow("retryable");
    await expect(third).resolves.toBe(true);
    expect(order).toEqual(["first:start", "first:end", "second", "third"]);
  });
});
