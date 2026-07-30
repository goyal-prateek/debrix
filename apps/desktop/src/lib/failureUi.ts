import type {
  Failure,
  FailureErrorCode,
  FailureId,
  FailureServiceError,
} from "./types";
import type {
  FailureExperimentSection,
  FailureWorkspaceView,
} from "../app/router";
import { isBranchId, isOccurrenceId, type OccurrenceId } from "./branchIds";
import type { BranchId } from "./types";

const FAILURE_ID_RE = /^failure_[0-9a-hjkmnp-tv-z]{26}$/;
const FAILURE_ERROR_CODES = new Set<FailureErrorCode>([
  "TRACE_NOT_FOUND",
  "TRACE_NOT_FAILED",
  "TRACE_IN_FLIGHT",
  "EVIDENCE_CORRUPT",
  "FAILURE_NOT_FOUND",
  "VERSION_CONFLICT",
  "INVALID_TRANSITION",
  "VALIDATION_ERROR",
  "REPLAY_NOT_AVAILABLE",
  "REPLAY_ALREADY_ACTIVE",
  "BRANCH_NOT_FOUND",
  "INVALID_PARENT",
  "PARENT_NOT_COMPLETE",
  "BRANCH_ALREADY_ACTIVE",
  "INVALID_EDIT",
  "CONTROL_CONFLICT",
  "EXECUTION_MISMATCH",
  "SDK_INCOMPATIBLE",
  "CONTROL_LOST",
  "RESULT_SNAPSHOT_FAILED",
  "OUTCOME_CONTRACT_NOT_FOUND",
  "ACTUAL_CHANGE_NOT_FOUND",
  "INVALID_DEFINITION",
  "STALE_VERIFICATION",
  "VERIFICATION_CONFLICT",
  "VALIDATOR_MISMATCH",
  "NO_OVERRIDE_VIOLATION",
  "VERIFICATION_CONTROL_LOST",
  "REGRESSION_NOT_FOUND",
  "INTERNAL_ERROR",
]);

export function isFailureId(value: string): value is FailureId {
  return FAILURE_ID_RE.test(value);
}

export type FailureLookupStatus = "idle" | "loading" | "ready" | "error";
export type FailureActionState = {
  kind: "hidden" | "checking" | "promote" | "open" | "retry" | "busy";
  label: string;
  disabled: boolean;
};

export function failureActionState(
  hasTrace: boolean,
  lookupStatus: FailureLookupStatus,
  existingFailure: Failure | null,
  busy: boolean,
): FailureActionState {
  if (!hasTrace) return { kind: "hidden", label: "", disabled: true };
  if (busy) return { kind: "busy", label: "Saving Failure…", disabled: true };
  if (lookupStatus === "loading" || lookupStatus === "idle") {
    return { kind: "checking", label: "Checking Failure…", disabled: true };
  }
  if (lookupStatus === "error") {
    return { kind: "retry", label: "Retry Failure check", disabled: false };
  }
  if (existingFailure) {
    return { kind: "open", label: "Open Failure", disabled: false };
  }
  return { kind: "promote", label: "Promote to Failure", disabled: false };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export type FailureSelectionTarget = {
  failureId: FailureId;
  failureView: FailureWorkspaceView;
  investigationOpen?: boolean;
  experimentSection?: FailureExperimentSection;
  branchId?: BranchId;
  occurrenceId?: OccurrenceId;
  replace: true;
};

export function parseFailureSelection(
  value: unknown,
): FailureSelectionTarget | null {
  if (!isRecord(value) || typeof value.failureId !== "string") return null;
  if (!isFailureId(value.failureId)) return null;

  const failureView =
    value.view === "verification" || value.view === "audit"
      ? value.view
      : value.view === "experiments" ||
          value.view === "reproductions" ||
          value.view === "branches"
        ? "experiments"
        : "evidence";
  const investigationOpen = value.view === "notebook";
  const experimentSection =
    value.view === "reproductions"
      ? "baseline"
      : value.view === "branches"
        ? "branches"
        : undefined;
  if (value.branchId != null) {
    if (
      failureView !== "experiments" ||
      typeof value.branchId !== "string" ||
      !isBranchId(value.branchId)
    ) {
      return null;
    }
  }
  if (value.occurrenceId != null) {
    if (
      failureView !== "experiments" ||
      typeof value.occurrenceId !== "string" ||
      !isOccurrenceId(value.occurrenceId) ||
      typeof value.branchId !== "string" ||
      !isBranchId(value.branchId)
    ) {
      return null;
    }
  }
  return {
    failureId: value.failureId,
    failureView,
    ...(investigationOpen ? { investigationOpen: true } : {}),
    ...(experimentSection ? { experimentSection } : {}),
    ...(typeof value.branchId === "string"
      ? { branchId: value.branchId as BranchId }
      : {}),
    ...(typeof value.occurrenceId === "string"
      ? { occurrenceId: value.occurrenceId as OccurrenceId }
      : {}),
    replace: true,
  };
}

export function coerceFailureServiceError(
  value: unknown,
): FailureServiceError | null {
  if (!isRecord(value)) return null;
  const code = value.code;
  const message = value.message;
  if (
    typeof code !== "string" ||
    !FAILURE_ERROR_CODES.has(code as FailureErrorCode) ||
    typeof message !== "string"
  ) {
    return null;
  }
  return {
    code: code as FailureErrorCode,
    message,
    ...(isRecord(value.details) ? { details: value.details } : {}),
  };
}

export type FailureErrorPresentation = {
  title: string;
  message: string;
  retryable: boolean;
};

export function presentFailureError(
  error: FailureServiceError,
): FailureErrorPresentation {
  switch (error.code) {
    case "TRACE_NOT_FOUND":
      return {
        title: "Trace unavailable",
        message:
          "The source trace no longer exists. Refresh Traces and try again.",
        retryable: true,
      };
    case "TRACE_NOT_FAILED":
      return {
        title: "Failure signal required",
        message:
          "Debrix could not apply an accepted failure signal to this trace.",
        retryable: true,
      };
    case "TRACE_IN_FLIGHT":
      return {
        title: "Trace still running",
        message: "Wait for the root span to finish, then retry promotion.",
        retryable: true,
      };
    case "EVIDENCE_CORRUPT":
      {
        const reason =
          typeof error.details?.reason === "string"
            ? error.details.reason.trim()
            : "";
        const boundedReason =
          reason.length > 0 && reason.length <= 240 ? reason : null;
        return {
          title: "Evidence cannot be used",
          message: boundedReason
            ? `The saved evidence cannot be used safely: ${boundedReason}.`
            : "The saved evidence cannot be used safely. Capture a new trace and try again.",
          retryable: false,
        };
      }
    case "FAILURE_NOT_FOUND":
      return {
        title: "Failure unavailable",
        message: "This Failure could not be found. It may have been deleted.",
        retryable: false,
      };
    case "VERSION_CONFLICT":
      return {
        title: "Failure changed",
        message:
          "This Failure changed since it was loaded. Reload and try again.",
        retryable: true,
      };
    case "INVALID_TRANSITION":
      return {
        title: "Status change unavailable",
        message: "That Failure status change is not allowed.",
        retryable: false,
      };
    case "VALIDATION_ERROR": {
      const reason =
        typeof error.details?.reason === "string"
          ? ` ${error.details.reason}.`
          : "";
      return {
        title: "Invalid Failure request",
        message: `The Failure request is invalid.${reason}`,
        retryable: false,
      };
    }
    case "REPLAY_NOT_AVAILABLE":
      return {
        title: "Reproduction unavailable",
        message:
          typeof error.details?.reason === "string"
            ? error.details.reason
            : "This Failure does not contain the frozen outputs required for reproduction.",
        retryable: false,
      };
    case "REPLAY_ALREADY_ACTIVE":
      return {
        title: "Another replay is active",
        message:
          "Debrix supports one active replay at a time. Open the owning Failure or trace and cancel it before starting another.",
        retryable: false,
      };
    case "BRANCH_NOT_FOUND":
      return {
        title: "Branch unavailable",
        message:
          "This controlled branch could not be found. Refresh and try again.",
        retryable: true,
      };
    case "INVALID_PARENT":
      return {
        title: "Invalid branch parent",
        message: "The selected parent does not belong to this Failure.",
        retryable: false,
      };
    case "PARENT_NOT_COMPLETE":
      return {
        title: "Parent branch is not complete",
        message:
          "Complete the parent branch before creating a nested experiment from its result.",
        retryable: false,
      };
    case "BRANCH_ALREADY_ACTIVE":
      return {
        title: "Another controlled branch is active",
        message: "Finish or cancel the active branch before arming another.",
        retryable: false,
      };
    case "INVALID_EDIT":
      return {
        title: "Edited result is invalid",
        message:
          "The agent remains paused. Fix the highlighted JSON contract errors and continue again.",
        retryable: true,
      };
    case "CONTROL_CONFLICT":
      return {
        title: "Breakpoint state changed",
        message:
          "The controlled execution changed while this action was being applied. Refresh and retry.",
        retryable: true,
      };
    case "EXECUTION_MISMATCH":
      return {
        title: "Execution did not match the frozen prefix",
        message:
          "Debrix stopped this attempt because the live agent diverged before the selected breakpoint.",
        retryable: false,
      };
    case "SDK_INCOMPATIBLE":
      return {
        title: "SDK upgrade required",
        message:
          "The connected Debrix SDK does not support this controlled boundary.",
        retryable: false,
      };
    case "CONTROL_LOST":
      return {
        title: "Breakpoint control was lost",
        message:
          "Debrix failed the attempt closed because the controller disconnected or expired.",
        retryable: true,
      };
    case "RESULT_SNAPSHOT_FAILED":
      return {
        title: "Branch result could not be preserved",
        message:
          "The run finished, but Debrix could not freeze its result evidence.",
        retryable: false,
      };
    case "OUTCOME_CONTRACT_NOT_FOUND":
      return {
        title: "Define success first",
        message:
          "This Failure needs an outcome contract before verification can start.",
        retryable: false,
      };
    case "ACTUAL_CHANGE_NOT_FOUND":
      return {
        title: "Record the actual change first",
        message:
          "This Failure needs the real project change before verification can start.",
        retryable: false,
      };
    case "INVALID_DEFINITION":
      return {
        title: "Verification definition is invalid",
        message:
          typeof error.details?.reason === "string"
            ? error.details.reason
            : "Review the outcome or actual-change fields and try again.",
        retryable: false,
      };
    case "STALE_VERIFICATION":
      return {
        title: "Verification is stale",
        message:
          "The pinned outcome or actual change is no longer current. The evidence remains, but it cannot mark this Failure Fixed.",
        retryable: false,
      };
    case "VERIFICATION_CONFLICT":
      if (error.details?.reason === "verification_active") {
        return {
          title: "A verification run is still active",
          message:
            "Finish or cancel the active run in Verify fix, then arm this experiment again.",
          retryable: false,
        };
      }
      return {
        title: "Verification state changed",
        message:
          typeof error.details?.reason === "string"
            ? error.details.reason.replace(/_/g, " ")
            : "Refresh the verification state and try again.",
        retryable: true,
      };
    case "VALIDATOR_MISMATCH":
      return {
        title: "Verdict type does not match",
        message: "This attempt is pinned to a different outcome-contract type.",
        retryable: false,
      };
    case "NO_OVERRIDE_VIOLATION":
      return {
        title: "Diagnostic influence detected",
        message:
          "Debrix rejected this run because its evidence contains mock, replay, or controlled-branch influence.",
        retryable: false,
      };
    case "VERIFICATION_CONTROL_LOST":
      return {
        title: "Verification control was lost",
        message:
          "Debrix failed the run closed. Start a new attempt and invoke the original scenario again.",
        retryable: true,
      };
    case "REGRESSION_NOT_FOUND":
      return {
        title: "Regression unavailable",
        message: "This regression record could not be found.",
        retryable: false,
      };
    case "INTERNAL_ERROR":
      return {
        title: "Failure operation unavailable",
        message: "Debrix could not complete the Failure operation.",
        retryable: error.details?.retryable === true,
      };
  }
}

export function presentUnknownFailureError(): FailureErrorPresentation {
  return {
    title: "Failure operation unavailable",
    message: "Debrix could not complete the Failure operation.",
    retryable: false,
  };
}
