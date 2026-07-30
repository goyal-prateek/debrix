import type {
  ExperimentSessionStatus,
  FailureStatus,
  RegressionRecurrenceState,
  VerificationAttemptStatus,
  VerificationCompatibility,
} from "./types";

export type VisibleStateTone =
  | "neutral"
  | "info"
  | "warning"
  | "failure"
  | "success";

export type VisibleStatePresentation = {
  code: string;
  label: string;
  explanation: string;
  nextAction: string;
  tone: VisibleStateTone;
  terminal: boolean;
  retryable: boolean;
  blocksFixedProof: boolean;
};

export type EvidenceVisibleState =
  | "complete"
  | "partial"
  | "corrupt"
  | "unavailable";

export function evidenceStatePresentation(
  state: EvidenceVisibleState,
): VisibleStatePresentation {
  switch (state) {
    case "complete":
      return {
        code: "EVIDENCE_COMPLETE",
        label: "Complete recorded evidence",
        explanation:
          "The immutable source snapshot passed integrity checks and is ready for investigation.",
        nextAction: "Inspect the trace or start a controlled experiment.",
        tone: "success",
        terminal: false,
        retryable: false,
        blocksFixedProof: false,
      };
    case "partial":
      return {
        code: "EVIDENCE_PARTIAL",
        label: "Partial recorded evidence",
        explanation:
          "The snapshot is intact, but one or more expected evidence categories were not captured.",
        nextAction:
          "Review the listed gaps before deciding whether a new trace is required.",
        tone: "warning",
        terminal: false,
        retryable: true,
        blocksFixedProof: false,
      };
    case "corrupt":
      return {
        code: "EVIDENCE_CORRUPT",
        label: "Recorded evidence is corrupt",
        explanation:
          "Debrix could not verify the immutable snapshot and will not render it as trustworthy evidence.",
        nextAction: "Capture a new trace; the existing local data remains unchanged.",
        tone: "failure",
        terminal: true,
        retryable: false,
        blocksFixedProof: true,
      };
    case "unavailable":
      return {
        code: "EVIDENCE_UNAVAILABLE",
        label: "Recorded evidence is unavailable",
        explanation:
          "The snapshot could not be loaded safely, so Debrix is not inferring a result.",
        nextAction: "Retry the read or open recovery diagnostics.",
        tone: "failure",
        terminal: false,
        retryable: true,
        blocksFixedProof: true,
      };
  }
}

export function investigationStatePresentation(
  status: FailureStatus,
): VisibleStatePresentation {
  switch (status) {
    case "investigating":
      return {
        code: "INVESTIGATION_ACTIVE",
        label: "Investigation active",
        explanation: "The Failure is open for evidence review and controlled testing.",
        nextAction: "Record the next hypothesis or run the smallest useful experiment.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: false,
      };
    case "paused":
      return {
        code: "INVESTIGATION_PAUSED",
        label: "Investigation paused",
        explanation: "The evidence is preserved, but active investigation is paused.",
        nextAction: "Resume the Failure when an owner is ready to continue.",
        tone: "warning",
        terminal: false,
        retryable: true,
        blocksFixedProof: false,
      };
    case "dismissed":
      return {
        code: "INVESTIGATION_DISMISSED",
        label: "Failure dismissed",
        explanation: "The Failure is retained for history and is not being pursued.",
        nextAction: "Reopen it only when new evidence justifies investigation.",
        tone: "neutral",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "fixed":
      return {
        code: "FIXED_PROOF_RECORDED",
        label: "Fixed with no-override proof",
        explanation:
          "A current no-override verification passed and produced immutable Fixed proof.",
        nextAction: "Run or review the regression recipe to detect recurrence.",
        tone: "success",
        terminal: true,
        retryable: false,
        blocksFixedProof: false,
      };
  }
}

export function experimentStatePresentation(
  status: ExperimentSessionStatus | "control_failed" | "ready",
): VisibleStatePresentation {
  switch (status) {
    case "ready":
      return {
        code: "EXPERIMENT_READY",
        label: "Ready for a controlled experiment",
        explanation:
          "No experiment is active; the immutable original evidence remains the baseline.",
        nextAction: "Select one or more captured boundaries and describe the expected effect.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "draft":
      return {
        code: "EXPERIMENT_DRAFT",
        label: "Experiment draft",
        explanation: "The breakpoints are selected, but no controlled run is armed.",
        nextAction: "Review the boundaries, then arm the experiment.",
        tone: "neutral",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "armed":
    case "replaying":
      return {
        code: status === "armed" ? "EXPERIMENT_ARMED" : "EXPERIMENT_REPLAYING",
        label: status === "armed" ? "Experiment armed" : "Replaying recorded prefix",
        explanation:
          "Debrix is waiting for or replaying the user-owned scenario before the selected boundary.",
        nextAction: "Run the existing instrumented scenario and keep Debrix open.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "paused":
      return {
        code: "EXPERIMENT_WAITING",
        label: "Waiting for a breakpoint decision",
        explanation:
          "The scenario is paused at a captured boundary; no value changes until a decision is accepted.",
        nextAction: "Continue recorded, submit a valid edit, or cancel explicitly.",
        tone: "warning",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "running_live":
      return {
        code: "EXPERIMENT_RUNNING_LIVE",
        label: "Running live after controlled change",
        explanation:
          "The controlled decision was delivered and all later work is live provenance.",
        nextAction: "Let the scenario finish, then review diagnostic evidence.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "completed":
      return {
        code: "EXPERIMENT_COMPLETED",
        label: "Diagnostic run completed",
        explanation:
          "The exploratory result is frozen for comparison; it is not Fixed proof.",
        nextAction: "Assess the result, then run no-override verification for the real change.",
        tone: "success",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "cancelled":
      return {
        code: "EXPERIMENT_CANCELLED",
        label: "Experiment cancelled",
        explanation: "The controlled run ended without claiming a result.",
        nextAction: "Start a new experiment when the scenario is ready.",
        tone: "neutral",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "failed":
      return {
        code: "EXPERIMENT_FAILED",
        label: "Experiment failed",
        explanation:
          "The run ended before Debrix could freeze a trustworthy diagnostic result.",
        nextAction: "Review the stable failure code, fix the cause, and retry.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "control_failed":
      return {
        code: "EXPERIMENT_CONTROL_FAILED",
        label: "Experiment control failed closed",
        explanation:
          "Debrix lost safe control and did not infer or deliver another decision.",
        nextAction: "Review diagnostics and start a fresh controlled run.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "promoted":
      return {
        code: "EXPERIMENT_PROMOTED",
        label: "Diagnostic result promoted",
        explanation:
          "The completed result is retained as a controlled branch, not as Fixed proof.",
        nextAction: "Apply the real project change and run no-override verification.",
        tone: "success",
        terminal: true,
        retryable: false,
        blocksFixedProof: true,
      };
    case "discarded":
      return {
        code: "EXPERIMENT_DISCARDED",
        label: "Experiment discarded",
        explanation: "The draft or result was explicitly discarded from active work.",
        nextAction: "Create a new experiment if another controlled test is needed.",
        tone: "neutral",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
  }
}

export type ValidatorVisibleState =
  | "passed"
  | "failed"
  | "inconclusive"
  | "unavailable";

export function validatorStatePresentation(
  state: ValidatorVisibleState,
): VisibleStatePresentation {
  switch (state) {
    case "passed":
      return {
        code: "VALIDATOR_PASSED",
        label: "Validator passed",
        explanation: "The pinned validator accepted the captured result.",
        nextAction: "Confirm whether this is diagnostic or no-override verification.",
        tone: "success",
        terminal: true,
        retryable: false,
        blocksFixedProof: false,
      };
    case "failed":
      return {
        code: "VALIDATOR_FAILED",
        label: "Validator failed",
        explanation: "The pinned validator rejected the captured result.",
        nextAction: "Review the bounded result provenance before revising the change.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "inconclusive":
      return {
        code: "VALIDATOR_INCONCLUSIVE",
        label: "Validator inconclusive",
        explanation:
          "The available evidence cannot support either a pass or a failure.",
        nextAction: "Capture the missing evidence or run a more decisive validator.",
        tone: "warning",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "unavailable":
      return {
        code: "VALIDATOR_UNAVAILABLE",
        label: "Validator unavailable",
        explanation: "No trustworthy validator result is available.",
        nextAction: "Retry the external validator or record an explicit human verdict.",
        tone: "failure",
        terminal: false,
        retryable: true,
        blocksFixedProof: true,
      };
  }
}

export function verificationStatePresentation(
  state: VerificationAttemptStatus | "ready" | "stale",
): VisibleStatePresentation {
  switch (state) {
    case "ready":
      return {
        code: "VERIFICATION_READY",
        label: "Ready for no-override verification",
        explanation:
          "The outcome contract and real project change can be verified without controlled overrides.",
        nextAction: "Start verification and run the existing user-owned scenario.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "armed":
      return {
        code: "VERIFICATION_ARMED",
        label: "Verification armed",
        explanation: "One attempt is waiting to bind to its user-owned trace.",
        nextAction: "Run the scenario once with the provided one-time environment.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "bound":
      return {
        code: "VERIFICATION_BOUND",
        label: "Verification running",
        explanation: "The attempt is bound to one trace and controlled overrides are forbidden.",
        nextAction: "Let the scenario finish while Debrix freezes evidence.",
        tone: "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "awaiting_result":
      return {
        code: "VERIFICATION_AWAITING_RESULT",
        label: "No-override evidence ready",
        explanation: "The immutable result passed the no-override provenance audit.",
        nextAction: "Run or record the pinned validator outcome.",
        tone: "warning",
        terminal: false,
        retryable: false,
        blocksFixedProof: true,
      };
    case "passed":
      return {
        code: "VERIFICATION_PASSED",
        label: "Verification passed",
        explanation:
          "The pinned current outcome passed; Fixed proof is recorded only when compatibility is current.",
        nextAction: "Review the Fixed proof or resolve any stale revision warning.",
        tone: "success",
        terminal: true,
        retryable: false,
        blocksFixedProof: false,
      };
    case "failed":
      return {
        code: "VERIFICATION_FAILED",
        label: "Verification failed",
        explanation: "The no-override result did not satisfy the pinned outcome.",
        nextAction: "Revise the actual change, then start a new verification attempt.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "inconclusive":
      return {
        code: "VERIFICATION_INCONCLUSIVE",
        label: "Verification inconclusive",
        explanation:
          "The no-override evidence cannot prove either success or failure.",
        nextAction: "Capture the missing evidence or choose a decisive validator.",
        tone: "warning",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "cancelled":
      return {
        code: "VERIFICATION_CANCELLED",
        label: "Verification cancelled",
        explanation: "The attempt ended without an outcome or Fixed proof.",
        nextAction: "Start a new attempt when the scenario is ready.",
        tone: "neutral",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "control_failed":
      return {
        code: "VERIFICATION_CONTROL_FAILED",
        label: "Verification control failed closed",
        explanation:
          "Debrix could not prove safe ownership or no-override provenance.",
        nextAction: "Review the stable failure code and start a fresh attempt.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
    case "stale":
      return {
        code: "VERIFICATION_STALE",
        label: "Verification result is stale",
        explanation:
          "The result is preserved, but its pinned contract or actual-change revision is no longer current.",
        nextAction: "Run a new no-override attempt against the current revisions.",
        tone: "warning",
        terminal: true,
        retryable: true,
        blocksFixedProof: true,
      };
  }
}

export function compatibilityStatePresentation(
  compatibility: VerificationCompatibility,
): VisibleStatePresentation | null {
  return compatibility === "current"
    ? null
    : verificationStatePresentation("stale");
}

export function regressionStatePresentation(
  state: RegressionRecurrenceState | "archived",
): VisibleStatePresentation {
  switch (state) {
    case "not_run":
      return {
        code: "REGRESSION_NOT_RUN",
        label: "Regression not run",
        explanation: "The current immutable recipe has no rerun result.",
        nextAction: "Start the first user-owned no-override rerun.",
        tone: "neutral",
        terminal: false,
        retryable: false,
        blocksFixedProof: false,
      };
    case "armed":
    case "bound":
    case "awaiting_result":
      return {
        code: `REGRESSION_${state.toUpperCase()}`,
        label:
          state === "armed"
            ? "Regression armed"
            : state === "bound"
              ? "Regression running"
              : "Regression evidence ready",
        explanation:
          state === "awaiting_result"
            ? "No-override evidence is frozen and waiting for the pinned outcome."
            : "The current recipe is running through the no-override path.",
        nextAction:
          state === "awaiting_result"
            ? "Record or evaluate the pinned outcome."
            : "Let the user-owned scenario finish.",
        tone: state === "awaiting_result" ? "warning" : "info",
        terminal: false,
        retryable: false,
        blocksFixedProof: false,
      };
    case "passed":
      return {
        code: "REGRESSION_PASSED",
        label: "Regression passed",
        explanation: "The current recipe passed and did not reproduce the Failure.",
        nextAction: "Keep the result as the latest recurrence check.",
        tone: "success",
        terminal: true,
        retryable: false,
        blocksFixedProof: false,
      };
    case "recurrence_detected":
      return {
        code: "REGRESSION_RECURRENCE_DETECTED",
        label: "Recurrence detected",
        explanation: "The current recipe failed and reproduced the Failure.",
        nextAction: "Reopen the Failure and investigate the new recurrence evidence.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "failed_historical":
      return {
        code: "REGRESSION_HISTORICAL_FAILURE",
        label: "Older recipe detected recurrence",
        explanation:
          "A prior recipe revision failed; it does not describe the current recipe result.",
        nextAction: "Rerun the current recipe before drawing a conclusion.",
        tone: "warning",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "inconclusive":
      return {
        code: "REGRESSION_INCONCLUSIVE",
        label: "Regression inconclusive",
        explanation: "The rerun cannot establish whether the Failure recurred.",
        nextAction: "Capture the missing evidence and rerun the current recipe.",
        tone: "warning",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "cancelled":
      return {
        code: "REGRESSION_CANCELLED",
        label: "Regression cancelled",
        explanation: "The rerun ended without a recurrence result.",
        nextAction: "Start a new rerun when the scenario is ready.",
        tone: "neutral",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "control_failed":
      return {
        code: "REGRESSION_CONTROL_FAILED",
        label: "Regression control failed closed",
        explanation: "Debrix could not preserve safe no-override control for the rerun.",
        nextAction: "Review the stable failure code and retry from a fresh attempt.",
        tone: "failure",
        terminal: true,
        retryable: true,
        blocksFixedProof: false,
      };
    case "archived":
      return {
        code: "REGRESSION_ARCHIVED",
        label: "Regression archived",
        explanation: "The recipe and history are preserved but are no longer active.",
        nextAction: "Generate a new regression from a current Fixed proof if needed.",
        tone: "neutral",
        terminal: true,
        retryable: false,
        blocksFixedProof: false,
      };
  }
}
