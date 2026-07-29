import { describe, expect, it } from "vitest";
import type {
  FailureVerificationSetup,
  VerificationAttempt,
  VerificationLaunch,
} from "./types";
import {
  compatibilityCopy,
  composeVerificationCommand,
  isActiveVerification,
  isCurrentVerificationLaunch,
  parseJsonScalarInput,
  regressionRecurrenceCopy,
  selectAttemptOutcomeContract,
  selectLatestVerificationAttempt,
  verificationEnvironmentText,
  verificationStartActionLabel,
  verificationStatusCopy,
  verificationStep,
} from "./failureVerification";

const attempt = (
  status: VerificationAttempt["status"],
  createdAt = "2026-07-26T00:00:00.000Z",
): VerificationAttempt =>
  ({
    id: "verification_01arz3ndektsv4rrffq69g5fav",
    failureId: "failure_01arz3ndektsv4rrffq69g5fav",
    failureVersion: 1,
    contractId: "outcome_contract_01arz3ndektsv4rrffq69g5fav",
    contractRevision: 1,
    actualChangeId: "actual_change_01arz3ndektsv4rrffq69g5fav",
    actualChangeRevision: 1,
    purpose: "fix_verification",
    regressionId: null,
    regressionRecipeRevision: null,
    originalSnapshotId: "snapshot_1",
    originalSnapshotDigest: "a".repeat(64),
    status,
    protocolVersion: 1,
    boundTraceId: null,
    boundRuntimeSpanId: null,
    sdk: null,
    noOverrideAudit: null,
    version: 1,
    failureCode: null,
    failureMessage: null,
    createdAt,
    boundAt: null,
    evidenceReadyAt: null,
    updatedAt: createdAt,
    completedAt: null,
  }) as VerificationAttempt;

const setup = (contract: boolean, change: boolean): FailureVerificationSetup =>
  ({
    failureId: "failure_01arz3ndektsv4rrffq69g5fav",
    outcomeContract: contract ? {} : null,
    actualChange: change ? {} : null,
    readyToArm: contract && change,
  }) as FailureVerificationSetup;

describe("Failure verification presentation", () => {
  it("accepts JSON strings whose outer quotes were smartened by macOS", () => {
    expect(parseJsonScalarInput('"auto_refund"')).toBe("auto_refund");
    expect(parseJsonScalarInput("“auto_refund”")).toBe("auto_refund");
    expect(parseJsonScalarInput('“auto_refund"')).toBe("auto_refund");
  });

  it("derives the four progressive workflow steps", () => {
    expect(verificationStep(setup(false, false), null, false)).toBe(1);
    expect(verificationStep(setup(true, false), null, false)).toBe(2);
    expect(verificationStep(setup(true, true), attempt("armed"), false)).toBe(
      3,
    );
    expect(
      verificationStep(setup(true, true), attempt("awaiting_result"), false),
    ).toBe(4);
    expect(verificationStep(setup(true, true), attempt("passed"), true)).toBe(4);
  });

  it("selects the latest attempt and closes active status precisely", () => {
    const older = attempt("control_failed", "2026-07-26T00:00:00.000Z");
    const newer = {
      ...attempt("bound", "2026-07-26T01:00:00.000Z"),
      id: "verification_01arz3ndektsv4rrffq69g5faw",
    } as VerificationAttempt;
    expect(selectLatestVerificationAttempt([older, newer])).toBe(newer);
    expect(isActiveVerification(newer)).toBe(true);
    expect(isActiveVerification(older)).toBe(false);
  });

  it("keeps one-time launch controls only for the matching active attempt", () => {
    const armed = attempt("armed");
    const launch = {
      attempt: armed,
      runToken: "a".repeat(43),
      environment: {
        DEBRIX_VERIFICATION_ATTEMPT_ID: armed.id,
        DEBRIX_VERIFICATION_TOKEN: "a".repeat(43),
      },
    } as VerificationLaunch;

    expect(isCurrentVerificationLaunch(launch, armed)).toBe(true);
    expect(
      isCurrentVerificationLaunch(launch, {
        ...armed,
        status: "passed",
      }),
    ).toBe(false);
    expect(
      isCurrentVerificationLaunch(launch, {
        ...armed,
        id: "verification_01arz3ndektsv4rrffq69g5faw",
      }),
    ).toBe(false);
  });

  it("resolves outcome input from the attempt-pinned revision", () => {
    const pinnedAttempt = attempt("awaiting_result");
    const pinned = {
      contractId: pinnedAttempt.contractId,
      revision: 1,
      contractType: "deterministic_test",
      definition: { testRef: "tests/original.py" },
    };
    const current = {
      contractId: pinnedAttempt.contractId,
      revision: 2,
      contractType: "state_predicate",
      definition: { stateRef: "orders/latest", expression: "status == 'ok'" },
    };
    const revisionedSetup = {
      ...setup(true, true),
      outcomeContract: {
        currentRevision: 2,
        revisions: [pinned, current],
      },
    } as FailureVerificationSetup;
    expect(selectAttemptOutcomeContract(revisionedSetup, pinnedAttempt)).toBe(
      pinned,
    );
  });

  it("describes state and staleness without relying on color", () => {
    expect(verificationStatusCopy(attempt("awaiting_result"))).toContain(
      "Record an explicit outcome",
    );
    expect(compatibilityCopy("stale_contract_and_actual_change")).toContain(
      "both changed",
    );
    expect(regressionRecurrenceCopy("recurrence_detected")).toContain(
      "failure recurred",
    );
    expect(regressionRecurrenceCopy("failed_historical")).toContain(
      "older recipe",
    );
    expect(verificationStartActionLabel(attempt("failed"))).toBe(
      "Retry verification",
    );
    expect(verificationStartActionLabel(attempt("armed"))).toBe(
      "Start verification",
    );
  });

  it("copies only environment exports and never invents a project command", () => {
    const launch = {
      attempt: attempt("armed"),
      runToken: "a".repeat(43),
      environment: {
        DEBRIX_VERIFICATION_ATTEMPT_ID:
          "verification_01arz3ndektsv4rrffq69g5fav",
        DEBRIX_VERIFICATION_TOKEN: "a".repeat(43),
      },
    } as VerificationLaunch;
    const text = verificationEnvironmentText(launch);
    expect(text).toContain("DEBRIX_VERIFICATION_ATTEMPT_ID");
    expect(text).toContain("DEBRIX_VERIFICATION_TOKEN");
    expect(text).not.toContain("python ");
    expect(text).not.toContain("npm ");
    expect(composeVerificationCommand("uv run python fail_run.py", launch)).toBe(
      `env DEBRIX_VERIFICATION_ATTEMPT_ID='verification_01arz3ndektsv4rrffq69g5fav' DEBRIX_VERIFICATION_TOKEN='${"a".repeat(43)}' uv run python fail_run.py`,
    );
    expect(composeVerificationCommand("  ", launch)).toBe("");
  });
});
