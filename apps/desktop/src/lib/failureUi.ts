import type {
  Failure,
  FailureErrorCode,
  FailureId,
  FailureServiceError,
} from "./types";
import type { FailureWorkspaceView } from "../app/router";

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
  replace: true;
};

export function parseFailureSelection(
  value: unknown,
): FailureSelectionTarget | null {
  if (!isRecord(value) || typeof value.failureId !== "string") return null;
  if (!isFailureId(value.failureId)) return null;

  const failureView =
    value.view === "notebook" || value.view === "reproductions"
      ? value.view
      : "evidence";
  return { failureId: value.failureId, failureView, replace: true };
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
        message: "The source trace no longer exists. Refresh Traces and try again.",
        retryable: true,
      };
    case "TRACE_NOT_FAILED":
      return {
        title: "Failure signal required",
        message: "Debrix could not apply an accepted failure signal to this trace.",
        retryable: true,
      };
    case "TRACE_IN_FLIGHT":
      return {
        title: "Trace still running",
        message: "Wait for the root span to finish, then retry promotion.",
        retryable: true,
      };
    case "EVIDENCE_CORRUPT":
      return {
        title: "Evidence could not be preserved",
        message: "No Failure was created because the source evidence could not be frozen safely.",
        retryable: false,
      };
    case "FAILURE_NOT_FOUND":
      return {
        title: "Failure unavailable",
        message: "This Failure could not be found. It may have been deleted.",
        retryable: false,
      };
    case "VERSION_CONFLICT":
      return {
        title: "Failure changed",
        message: "This Failure changed since it was loaded. Reload and try again.",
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
