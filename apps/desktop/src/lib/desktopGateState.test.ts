import { describe, expect, it } from "vitest";
import {
  deriveDesktopGateDecision,
  optionalUpdateIsDismissed,
  type DesktopGateSnapshot,
  type GatePolicy,
} from "./desktopGateState";

const now = Date.parse("2026-07-30T04:00:00Z");

function policy(updatePolicy: GatePolicy["updatePolicy"]): GatePolicy {
  return {
    releaseChannel: "gate",
    latestVersion: updatePolicy === "NONE" ? "0.1.0" : "0.2.0",
    minimumSupportedVersion: "0.1.0",
    updatePolicy,
    offlineGraceSeconds: 259_200,
    disabledFeatures: [],
    configVersion: 1,
  };
}

function gate(
  updatePolicy: GatePolicy["updatePolicy"],
  receivedAt = "2026-07-30T03:00:00Z",
  status: DesktopGateSnapshot["status"] = "READY",
): DesktopGateSnapshot {
  return {
    status,
    lastValidPolicy: { receivedAt, policy: policy(updatePolicy) },
  };
}

const authenticated = {
  status: "AUTHENTICATED" as const,
  accountId: "account-id",
  sessionExpiresAt: "2026-08-29T04:00:00Z",
};

describe("deriveDesktopGateDecision", () => {
  it("covers first-run, auth, current, optional, and required states", () => {
    expect(deriveDesktopGateDecision(null, null, now).kind).toBe("loading");
    expect(
      deriveDesktopGateDecision({ status: "SIGNED_OUT" }, null, now).kind,
    ).toBe("auth-required");
    expect(deriveDesktopGateDecision(authenticated, gate("NONE"), now).kind).toBe(
      "normal",
    );
    expect(
      deriveDesktopGateDecision(authenticated, gate("OPTIONAL"), now).kind,
    ).toBe("optional-update");
    expect(
      deriveDesktopGateDecision(authenticated, gate("REQUIRED"), now).kind,
    ).toBe("required-update");
    expect(
      deriveDesktopGateDecision(
        authenticated,
        { status: "DEGRADED", lastValidPolicy: null },
        now,
      ).kind,
    ).toBe("recovery");
  });

  it("uses the earlier policy/session deadline for offline grace", () => {
    const offlineAuth = {
      status: "DEGRADED" as const,
      accountId: "account-id",
      sessionExpiresAt: "2026-07-30T05:00:00Z",
    };
    const within = deriveDesktopGateDecision(
      offlineAuth,
      gate("REQUIRED", "2026-07-30T03:00:00Z", "DEGRADED"),
      now,
    );
    expect(within).toMatchObject({
      kind: "offline-grace",
      productMode: "required-update",
      expiresAt: "2026-07-30T05:00:00.000Z",
    });
    expect(
      deriveDesktopGateDecision(offlineAuth, gate("NONE"), now + 3_600_001).kind,
    ).toBe("grace-expired");
  });

  it("fails safely on clock rollback or malformed timestamps", () => {
    expect(
      deriveDesktopGateDecision(
        authenticated,
        gate("NONE", "2026-07-30T04:06:00Z"),
        now,
      ).kind,
    ).toBe("recovery");
    expect(
      deriveDesktopGateDecision(authenticated, gate("NONE", "not-a-time"), now)
        .kind,
    ).toBe("recovery");
  });
});

describe("optional update reminders", () => {
  it("supports per-version skip and remind-tomorrow state", () => {
    const values = new Map<string, string>();
    const storage = { getItem: (key: string) => values.get(key) ?? null };
    expect(optionalUpdateIsDismissed("0.2.0", storage, now)).toBe(false);
    values.set("debrix.update.optional.0.2.0", "skip");
    expect(optionalUpdateIsDismissed("0.2.0", storage, now)).toBe(true);
    values.set(
      "debrix.update.optional.0.2.0",
      `remind:${now + 24 * 60 * 60 * 1000}`,
    );
    expect(optionalUpdateIsDismissed("0.2.0", storage, now)).toBe(true);
    expect(
      optionalUpdateIsDismissed(
        "0.2.0",
        storage,
        now + 24 * 60 * 60 * 1000 + 1,
      ),
    ).toBe(false);
  });
});
