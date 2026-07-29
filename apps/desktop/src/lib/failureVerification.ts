import type {
  FailureVerificationSetup,
  RegressionRecurrenceState,
  VerificationAttempt,
  VerificationCompatibility,
  VerificationLaunch,
} from "./types";

export type VerificationStep = 1 | 2 | 3 | 4;

export const VERIFICATION_STEPS = [
  "Define success",
  "Record change",
  "Run scenario",
  "Record verdict and evidence",
] as const;

export function parseJsonScalarInput(value: string): unknown {
  const trimmed = value.trim();
  const normalized = trimmed
    .replace(/^[“”]/, '"')
    .replace(/[“”]$/, '"');
  return JSON.parse(normalized);
}

export function isActiveVerification(
  attempt: VerificationAttempt | null,
): boolean {
  return (
    attempt?.status === "armed" ||
    attempt?.status === "bound" ||
    attempt?.status === "awaiting_result"
  );
}

export function isCurrentVerificationLaunch(
  launch: VerificationLaunch | null,
  attempt: VerificationAttempt | null,
): boolean {
  return Boolean(
    launch &&
      attempt &&
      launch.attempt.id === attempt.id &&
      isActiveVerification(attempt),
  );
}

export function selectLatestVerificationAttempt(
  attempts: VerificationAttempt[],
): VerificationAttempt | null {
  return (
    attempts
      .slice()
      .sort(
        (left, right) =>
          right.createdAt.localeCompare(left.createdAt) ||
          right.id.localeCompare(left.id),
      )[0] ?? null
  );
}

export function selectAttemptOutcomeContract(
  setup: FailureVerificationSetup | null,
  attempt: VerificationAttempt | null,
) {
  if (!attempt) return null;
  return (
    setup?.outcomeContract?.revisions.find(
      (revision) =>
        revision.contractId === attempt.contractId &&
        revision.revision === attempt.contractRevision,
    ) ?? null
  );
}

export function verificationStep(
  setup: FailureVerificationSetup | null,
  attempt: VerificationAttempt | null,
  hasCompletion: boolean,
): VerificationStep {
  if (!setup?.outcomeContract) return 1;
  if (!setup.actualChange) return 2;
  if (hasCompletion) return 4;
  if (attempt?.status === "awaiting_result") return 4;
  if (
    attempt?.status === "passed" ||
    attempt?.status === "failed" ||
    attempt?.status === "inconclusive"
  ) {
    return 4;
  }
  return 3;
}

export function verificationStatusCopy(
  attempt: Pick<VerificationAttempt, "status"> | null,
): string {
  if (!attempt) return "Ready to start a no-override run.";
  switch (attempt.status) {
    case "armed":
      return "Waiting for the user-owned scenario to bind.";
    case "bound":
      return "The scenario is running on the one bound trace.";
    case "awaiting_result":
      return "No-override evidence is frozen. Record an explicit outcome.";
    case "passed":
      return "The pinned outcome passed.";
    case "failed":
      return "The pinned outcome failed.";
    case "inconclusive":
      return "The pinned outcome was inconclusive.";
    case "cancelled":
      return "The attempt was cancelled. Start a new attempt when ready.";
    case "control_failed":
      return "Debrix failed this attempt closed. Review the reason and retry.";
  }
}

export function verificationStartActionLabel(
  attempt: Pick<VerificationAttempt, "purpose" | "status"> | null,
): "Start verification" | "Retry verification" {
  return attempt?.purpose === "fix_verification" &&
    (attempt.status === "passed" ||
      attempt.status === "failed" ||
      attempt.status === "inconclusive" ||
      attempt.status === "cancelled" ||
      attempt.status === "control_failed")
    ? "Retry verification"
    : "Start verification";
}

export function regressionRecurrenceCopy(
  state: RegressionRecurrenceState,
): string {
  switch (state) {
    case "not_run":
      return "Ready for its first user-owned rerun.";
    case "armed":
      return "Waiting for the user-owned regression scenario to bind.";
    case "bound":
      return "The regression scenario is running on one bound trace.";
    case "awaiting_result":
      return "No-override evidence is frozen. Record the pinned outcome.";
    case "passed":
      return "The current recipe passed; the failure did not recur.";
    case "inconclusive":
      return "The latest rerun was inconclusive.";
    case "cancelled":
      return "The latest rerun was cancelled.";
    case "control_failed":
      return "Debrix failed the latest rerun closed.";
    case "recurrence_detected":
      return "The current recipe failed; the failure recurred.";
    case "failed_historical":
      return "An older recipe failed; revise or rerun the current recipe.";
  }
}

export function compatibilityCopy(
  compatibility: VerificationCompatibility,
): string {
  switch (compatibility) {
    case "current":
      return "The verdict matches the current outcome contract and actual change.";
    case "stale_contract":
      return "The outcome contract changed after this run. The verdict is preserved but cannot mark Fixed.";
    case "stale_actual_change":
      return "The actual change changed after this run. The verdict is preserved but cannot mark Fixed.";
    case "stale_contract_and_actual_change":
      return "The outcome contract and actual change both changed after this run. The verdict is preserved but cannot mark Fixed.";
  }
}

export function verificationEnvironmentText(
  launch: VerificationLaunch,
): string {
  return [
    `export DEBRIX_VERIFICATION_ATTEMPT_ID='${launch.environment.DEBRIX_VERIFICATION_ATTEMPT_ID}'`,
    `export DEBRIX_VERIFICATION_TOKEN='${launch.environment.DEBRIX_VERIFICATION_TOKEN}'`,
  ].join("\n");
}

function shellSingleQuote(value: string): string {
  return `'${value.split("'").join("'\"'\"'")}'`;
}

/**
 * Compose a single command that works in fish and zsh without mutating the
 * engineer's shell. The caller owns the command; Debrix keeps it volatile.
 */
export function composeVerificationCommand(
  existingCommand: string,
  launch: VerificationLaunch,
): string {
  const command = existingCommand.trim();
  if (!command) return "";
  return [
    "env",
    `DEBRIX_VERIFICATION_ATTEMPT_ID=${shellSingleQuote(
      launch.environment.DEBRIX_VERIFICATION_ATTEMPT_ID,
    )}`,
    `DEBRIX_VERIFICATION_TOKEN=${shellSingleQuote(
      launch.environment.DEBRIX_VERIFICATION_TOKEN,
    )}`,
    command,
  ].join(" ");
}
