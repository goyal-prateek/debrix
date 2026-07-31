import { describe, expect, it } from "vitest";
import type { Failure, FailureServiceError } from "./types";
import {
  coerceFailureServiceError,
  failureActionState,
  isFailureId,
  parseFailureSelection,
  presentFailureError,
} from "./failureUi";

const failure: Failure = {
  id: "failure_01arz3ndektsv4rrffq69g5fav",
  displayNumber: 42,
  title: "Root failed",
  status: "investigating",
  ownerLabel: null,
  version: 1,
  createdAt: "2026-07-22T00:00:00.000Z",
  updatedAt: "2026-07-22T00:00:00.000Z",
  lastActivityAt: "2026-07-22T00:00:00.000Z",
  outcomeContractState: "not_defined",
};

describe("Failure IDs", () => {
  it("accepts only the canonical lowercase Crockford ULID form", () => {
    expect(isFailureId(failure.id)).toBe(true);
    expect(isFailureId("failure_01ARZ3NDEKTSV4RRFFQ69G5FAV")).toBe(false);
    expect(isFailureId("failure_01arz3ndektsv4rrffq69g5fai")).toBe(false);
    expect(isFailureId("failure_2026-0042")).toBe(false);
  });

  it("parses strict select-failure payloads and normalizes workspace views", () => {
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "evidence",
        branchId: null,
        occurrenceId: null,
      }),
    ).toEqual({
      failureId: failure.id,
      failureView: "evidence",
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "audit",
        branchId: null,
        occurrenceId: null,
      }),
    ).toEqual({
      failureId: failure.id,
      failureView: "audit",
      replace: true,
    });
    expect(
      parseFailureSelection({ failureId: failure.id, view: "notebook" }),
    ).toEqual({
      failureId: failure.id,
      failureView: "evidence",
      investigationOpen: true,
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "reproductions",
      }),
    ).toEqual({
      failureId: failure.id,
      failureView: "experiments",
      experimentSection: "baseline",
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "verification",
        branchId: null,
        occurrenceId: null,
      }),
    ).toEqual({
      failureId: failure.id,
      failureView: "verification",
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "branches",
        branchId: "branch_01arz3ndektsv4rrffq69g5fav",
        occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
      }),
    ).toEqual({
      failureId: failure.id,
      failureView: "experiments",
      experimentSection: "branches",
      branchId: "branch_01arz3ndektsv4rrffq69g5fav",
      occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id,
        view: "branches",
        branchId: "bad",
      }),
    ).toBeNull();
    expect(
      parseFailureSelection({ failureId: failure.id, view: "future" }),
    ).toEqual({
      failureId: failure.id,
      failureView: "evidence",
      replace: true,
    });
    expect(
      parseFailureSelection({
        failureId: failure.id.toUpperCase(),
        view: "notebook",
      }),
    ).toBeNull();
    expect(parseFailureSelection({ failureId: "not-a-failure" })).toBeNull();
    expect(parseFailureSelection(null)).toBeNull();
  });
});

describe("failureActionState", () => {
  it("covers hidden, checking, promote, open, retry, and busy states", () => {
    expect(failureActionState(false, "idle", null, false)).toEqual({
      kind: "hidden",
      label: "",
      disabled: true,
    });
    expect(failureActionState(true, "loading", null, false)).toEqual({
      kind: "checking",
      label: "Checking Failure…",
      disabled: true,
    });
    expect(failureActionState(true, "ready", null, false)).toEqual({
      kind: "promote",
      label: "Promote to Failure",
      disabled: false,
    });
    expect(failureActionState(true, "ready", failure, false)).toEqual({
      kind: "open",
      label: "Open Failure",
      disabled: false,
    });
    expect(failureActionState(true, "error", null, false)).toEqual({
      kind: "retry",
      label: "Retry Failure check",
      disabled: false,
    });
    expect(failureActionState(true, "ready", null, true)).toEqual({
      kind: "busy",
      label: "Saving Failure…",
      disabled: true,
    });
  });
});

describe("Failure error presentation", () => {
  const cases: Array<[FailureServiceError["code"], string, boolean]> = [
    ["TRACE_NOT_FOUND", "source trace no longer exists", true],
    ["TRACE_NOT_FAILED", "failure signal", true],
    ["TRACE_IN_FLIGHT", "root span", true],
    ["EVIDENCE_CORRUPT", "Capture a new trace", false],
    ["FAILURE_NOT_FOUND", "could not be found", false],
    ["VERSION_CONFLICT", "changed since", true],
    ["INVALID_TRANSITION", "status change", false],
    ["VALIDATION_ERROR", "invalid", false],
    ["REPLAY_NOT_AVAILABLE", "frozen outputs", false],
    ["REPLAY_ALREADY_ACTIVE", "one active replay", false],
  ];

  it.each(cases)(
    "maps %s to safe actionable copy",
    (code, phrase, retryable) => {
      const result = presentFailureError({
        code,
        message: "backend",
        details: {},
      });
      expect(result.message).toContain(phrase);
      expect(result.retryable).toBe(retryable);
    },
  );

  it("honors only the sanitized retryable flag for INTERNAL_ERROR", () => {
    expect(
      presentFailureError({
        code: "INTERNAL_ERROR",
        message: "backend",
        details: { operation: "promote", retryable: true },
      }).retryable,
    ).toBe(true);
    expect(
      presentFailureError({
        code: "INTERNAL_ERROR",
        message: "backend",
        details: { retryable: false },
      }).retryable,
    ).toBe(false);
  });

  it("surfaces a bounded evidence-corruption reason", () => {
    expect(
      presentFailureError({
        code: "EVIDENCE_CORRUPT",
        message: "backend",
        details: {
          component: "snapshot",
          identifier: "replay_sequence",
          reason: "multiple controlled spans share one replay sequence",
        },
      }).message,
    ).toBe(
      "The saved evidence cannot be used safely: multiple controlled spans share one replay sequence.",
    );

    expect(
      presentFailureError({
        code: "EVIDENCE_CORRUPT",
        message: "backend",
        details: { reason: "x".repeat(241) },
      }).message,
    ).toContain("Capture a new trace");
  });

  it("coerces structured Tauri errors and rejects untrusted shapes", () => {
    expect(
      coerceFailureServiceError({
        code: "TRACE_IN_FLIGHT",
        message: "safe",
        details: { traceId: "abc" },
      }),
    ).toEqual({
      code: "TRACE_IN_FLIGHT",
      message: "safe",
      details: { traceId: "abc" },
    });
    expect(coerceFailureServiceError("not structured")).toBeNull();
    expect(
      coerceFailureServiceError({ code: "NOT_REAL", message: "x" }),
    ).toBeNull();
  });
});
