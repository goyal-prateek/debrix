import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  DesktopLogin,
  DesktopStartupRecovery,
  type DesktopAuthSnapshot,
} from "./DesktopGateBoundary";
import {
  DesktopRecoveryPanel,
  DesktopUpdateBlocker,
  OptionalUpdateBanner,
} from "./DesktopPolicyBoundary";

const signedOut: DesktopAuthSnapshot = {
  status: "SIGNED_OUT",
  installationId: "00000000-0000-4000-8000-000000000001",
};

describe("DesktopLogin", () => {
  it("renders a keyboard-accessible invite-only email form", () => {
    const html = renderToStaticMarkup(
      <DesktopLogin onAuthenticated={() => undefined} snapshot={signedOut} />,
    );

    expect(html).toContain('for="desktop-auth-email"');
    expect(html).toContain('id="desktop-auth-email"');
    expect(html).toContain('type="email"');
    expect(html).toContain('autoComplete="email"');
    expect(html).toContain("Private Gate cohort");
    expect(html).toContain("Installing from a new invitation?");
    expect(html).toContain("The email form below is for an account you already verified.");
    expect(html).toContain("Already verified?");
    expect(html).toContain("Verified account email");
    expect(html).toContain("I have a one-time handoff code");
    expect(html).toContain('id="desktop-auth-handoff"');
    expect(html).toContain('autoComplete="off"');
    expect(html).not.toContain("00000000-0000-4000-8000-000000000001");
  });

  it("announces sanitized recovery errors without rendering identity data", () => {
    const html = renderToStaticMarkup(
      <DesktopLogin
        onAuthenticated={() => undefined}
        snapshot={{
          status: "DEGRADED",
          lastError: {
            code: "DESKTOP_AUTH_UNAVAILABLE",
            message: "Sign-in is temporarily unavailable.",
            requestId: "00000000-0000-4000-8000-000000000002",
            retryable: true,
          },
        }}
      />,
    );

    expect(html).toContain('role="alert"');
    expect(html).toContain("Sign-in is temporarily unavailable.");
    expect(html).toContain("Request 00000000-0000-4000-8000-000000000002");
    expect(html).not.toContain("@");
  });
});

describe("DesktopStartupRecovery", () => {
  it("blocks normal UI and offers only non-destructive recovery actions", () => {
    const html = renderToStaticMarkup(
      <DesktopStartupRecovery
        initial={{
          status: "RECOVERY_REQUIRED",
          code: "DATABASE_INTEGRITY_FAILED",
          message: "Local evidence could not be verified.",
          backupAvailable: true,
          backupAgeSeconds: 30,
          backupBytes: 4096,
          sourcePreserved: true,
        }}
      />,
    );

    expect(html).toContain("Recovery-only mode");
    expect(html).toContain("DATABASE_INTEGRITY_FAILED");
    expect(html).toContain("Restore verified backup");
    expect(html).toContain("Verify recovery backup");
    expect(html).toContain("Restart and retry source");
    expect(html).toContain("Sign out on this Mac");
    expect(html).toContain("Open local data folder");
    expect(html).toContain("Export recovery report");
    expect(html).toContain("has not opened an empty workspace");
    expect(html).not.toContain("Failure inbox");
    expect(html).not.toContain("Start experiment");
  });
});

const updateActions = {
  busy: false,
  error: null,
  onDiagnostics: () => undefined,
  onExport: () => undefined,
  onLogout: () => undefined,
  onRetry: () => undefined,
  onUpdate: () => undefined,
};

const requiredPolicy = {
  releaseChannel: "gate" as const,
  latestVersion: "1.0.0",
  minimumSupportedVersion: "1.0.0",
  updatePolicy: "REQUIRED" as const,
  offlineGraceSeconds: 259_200,
  disabledFeatures: [],
  configVersion: 1,
};

describe("desktop update enforcement", () => {
  it("keeps only update, auth, diagnostics, export, and recovery actions", () => {
    const html = renderToStaticMarkup(
      <DesktopUpdateBlocker
        actions={updateActions}
        policy={requiredPolicy}
      />,
    );

    expect(html).toContain("Update Debrix");
    expect(html).toContain("Retry safety check");
    expect(html).toContain("Diagnostics");
    expect(html).toContain("Export recovery report");
    expect(html).toContain("Sign out or change account");
    expect(html).not.toContain("trace_");
    expect(html).not.toContain("amazonaws.com");
  });

  it("offers all three optional-update decisions without blocking copy", () => {
    const html = renderToStaticMarkup(
      <OptionalUpdateBanner
        actions={updateActions}
        onRemind={() => undefined}
        onSkip={() => undefined}
        policy={{ ...requiredPolicy, updatePolicy: "OPTIONAL" }}
      />,
    );

    expect(html).toContain("Download");
    expect(html).toContain("Remind tomorrow");
    expect(html).toContain("Skip");
    expect(html).toContain("This update is optional");
  });

  it("makes grace expiry explicit and promises no evidence mutation", () => {
    const html = renderToStaticMarkup(
      <DesktopRecoveryPanel
        actions={updateActions}
        decision={{
          kind: "grace-expired",
          reason: "Reconnect and sign in again.",
        }}
      />,
    );

    expect(html).toContain("Recovery mode");
    expect(html).toContain("leaves all local evidence untouched");
    expect(html).toContain("Retry connection");
  });
});
