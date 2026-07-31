import { invoke } from "@tauri-apps/api/core";

export type CrashErrorCode =
  | "DIAGNOSTIC_TEST"
  | "STARTUP_FAILED"
  | "CONTROL_PLANE_UNAVAILABLE"
  | "AUTHENTICATION_UNAVAILABLE"
  | "UPDATE_FAILED"
  | "PERSISTENCE_FAILED"
  | "OTLP_RECEIVER_FAILED"
  | "MCP_SERVER_FAILED"
  | "FAILURE_WORKSPACE_FAILED"
  | "VERIFICATION_FAILED"
  | "TELEMETRY_FAILED"
  | "UNEXPECTED_PANIC";

export type CrashComponent =
  | "DESKTOP_RUNTIME"
  | "STARTUP"
  | "CONTROL_PLANE"
  | "AUTHENTICATION"
  | "UPDATES"
  | "PERSISTENCE"
  | "OTLP"
  | "MCP"
  | "FAILURE_WORKSPACE"
  | "VERIFICATION"
  | "TELEMETRY"
  | "DIAGNOSTICS";

export type CrashSeverity = "WARNING" | "ERROR" | "FATAL";

export type CrashEvent = {
  errorCode: CrashErrorCode;
  component: CrashComponent;
  severity: CrashSeverity;
};

export type CrashCaptureDisposition =
  | "QUEUED"
  | "NOT_CONSENTED"
  | "PROVIDER_DISABLED"
  | "QUEUE_FULL";

export type TestCrashDisposition =
  | "SENT"
  | "NOT_CONSENTED"
  | "PROVIDER_DISABLED"
  | "FAILED";

export function captureCrashEvent(
  input: CrashEvent,
): Promise<CrashCaptureDisposition> {
  return invoke<CrashCaptureDisposition>("capture_crash_event", { input });
}

export function sendTestCrashReport(): Promise<TestCrashDisposition> {
  return invoke<TestCrashDisposition>("send_test_crash_report");
}
