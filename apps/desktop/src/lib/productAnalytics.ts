import { invoke } from "@tauri-apps/api/core";

export type ProductAnalyticsEventName =
  | "APP_OPENED"
  | "AUTH_COMPLETED"
  | "FAILURE_OPENED"
  | "EXPERIMENT_STARTED"
  | "EXPERIMENT_COMPLETED"
  | "VERIFICATION_STARTED"
  | "VERIFICATION_COMPLETED"
  | "REGRESSION_STARTED"
  | "REGRESSION_COMPLETED"
  | "UPDATE_PROMPTED"
  | "UPDATE_INSTALLED"
  | "DIAGNOSTICS_EXPORTED";

export type AnalyticsRoute =
  | "FAILURES"
  | "TRACES"
  | "TOOL_MOCKS"
  | "CONNECTIONS"
  | "APPEARANCE"
  | "DATA_CAPTURE"
  | "PRIVACY"
  | "AUTH"
  | "UPDATE"
  | "DIAGNOSTICS"
  | "RECOVERY";

export type AnalyticsOutcome =
  | "SUCCEEDED"
  | "FAILED"
  | "CANCELLED"
  | "SKIPPED"
  | "BLOCKED";

export type DurationBucket =
  | "UNDER_ONE_SECOND"
  | "UNDER_TEN_SECONDS"
  | "UNDER_ONE_MINUTE"
  | "UNDER_FIVE_MINUTES"
  | "FIVE_MINUTES_OR_MORE";

export type CountBucket =
  | "ZERO"
  | "ONE"
  | "TWO_TO_FIVE"
  | "SIX_TO_TWENTY"
  | "TWENTY_ONE_OR_MORE";

export type ProductAnalyticsEvent = {
  event: ProductAnalyticsEventName;
  route?: AnalyticsRoute;
  outcome?: AnalyticsOutcome;
  durationBucket?: DurationBucket;
  countBucket?: CountBucket;
};

export type CaptureDisposition =
  | "QUEUED"
  | "NOT_CONSENTED"
  | "PROVIDER_DISABLED"
  | "QUEUE_FULL";

export function captureProductEvent(
  input: ProductAnalyticsEvent,
): Promise<CaptureDisposition> {
  return invoke<CaptureDisposition>("capture_product_event", { input });
}
