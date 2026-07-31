export type GateFetchStatus = "IDLE" | "REFRESHING" | "READY" | "DEGRADED";
export type UpdatePolicy = "NONE" | "OPTIONAL" | "REQUIRED";

export interface GatePolicy {
  releaseChannel: "gate" | "stable";
  latestVersion: string;
  minimumSupportedVersion: string;
  updatePolicy: UpdatePolicy;
  offlineGraceSeconds: number;
  disabledFeatures: string[];
  configVersion: number;
}

export interface CachedGatePolicy {
  receivedAt: string;
  requestId?: string | null;
  policy: GatePolicy;
}

export interface DesktopGateSnapshot {
  status: GateFetchStatus;
  lastValidPolicy?: CachedGatePolicy | null;
  lastError?: {
    code: string;
    message: string;
    requestId?: string | null;
    retryable: boolean;
  } | null;
}

export interface AuthGateSnapshot {
  status:
    | "BYPASSED"
    | "SIGNED_OUT"
    | "AUTHENTICATING"
    | "AUTHENTICATED"
    | "DEGRADED";
  accountId?: string | null;
  sessionExpiresAt?: string | null;
}

export type ProductPolicyMode = "normal" | "optional-update" | "required-update";

export type DesktopGateDecision =
  | { kind: "loading" }
  | { kind: "auth-required" }
  | { kind: "normal"; policy?: GatePolicy }
  | { kind: "optional-update"; policy: GatePolicy }
  | { kind: "required-update"; policy: GatePolicy }
  | {
      kind: "offline-grace";
      policy: GatePolicy;
      productMode: ProductPolicyMode;
      expiresAt: string;
    }
  | { kind: "grace-expired"; policy?: GatePolicy; reason: string }
  | { kind: "recovery"; policy?: GatePolicy; reason: string };

const CLOCK_SKEW_TOLERANCE_MS = 5 * 60 * 1000;

function policyMode(policy: GatePolicy): ProductPolicyMode {
  if (policy.updatePolicy === "REQUIRED") return "required-update";
  if (policy.updatePolicy === "OPTIONAL") return "optional-update";
  return "normal";
}

function onlineDecision(policy: GatePolicy): DesktopGateDecision {
  const mode = policyMode(policy);
  if (mode === "required-update") return { kind: mode, policy };
  if (mode === "optional-update") return { kind: mode, policy };
  return { kind: "normal", policy };
}

function parseTime(value: string | null | undefined): number | null {
  if (!value) return null;
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) ? parsed : null;
}

export function deriveDesktopGateDecision(
  auth: AuthGateSnapshot | null,
  gate: DesktopGateSnapshot | null,
  nowMs = Date.now(),
): DesktopGateDecision {
  if (!auth || auth.status === "AUTHENTICATING") return { kind: "loading" };
  if (auth.status === "BYPASSED") return { kind: "normal" };
  if (auth.status === "SIGNED_OUT") return { kind: "auth-required" };
  if (auth.status === "DEGRADED" && !auth.accountId) {
    return {
      kind: "recovery",
      reason: "The saved sign-in state could not be validated safely.",
    };
  }
  if (!gate) return { kind: "loading" };

  const cached = gate.lastValidPolicy;
  if (!cached) {
    if (gate.status === "IDLE" || gate.status === "REFRESHING") {
      return { kind: "loading" };
    }
    return {
      kind: "recovery",
      reason: "Debrix needs one valid control-plane response before product access.",
    };
  }

  const receivedAt = parseTime(cached.receivedAt);
  if (receivedAt === null) {
    return {
      kind: "recovery",
      policy: cached.policy,
      reason: "The cached control-plane timestamp is invalid.",
    };
  }
  if (receivedAt - nowMs > CLOCK_SKEW_TOLERANCE_MS) {
    return {
      kind: "recovery",
      policy: cached.policy,
      reason: "Correct this Mac's clock before continuing.",
    };
  }

  const policyDeadline =
    receivedAt + cached.policy.offlineGraceSeconds * 1000;
  const sessionDeadline = parseTime(auth.sessionExpiresAt);
  const safetyDeadline =
    sessionDeadline === null
      ? policyDeadline
      : Math.min(policyDeadline, sessionDeadline);
  if (nowMs > safetyDeadline) {
    return {
      kind: "grace-expired",
      policy: cached.policy,
      reason:
        "The last validated authorization is too old. Reconnect and sign in again.",
    };
  }

  const offline =
    auth.status === "DEGRADED" ||
    gate.status === "DEGRADED" ||
    gate.status === "IDLE" ||
    gate.status === "REFRESHING";
  if (offline) {
    return {
      kind: "offline-grace",
      policy: cached.policy,
      productMode: policyMode(cached.policy),
      expiresAt: new Date(safetyDeadline).toISOString(),
    };
  }
  return onlineDecision(cached.policy);
}

export const OPTIONAL_UPDATE_STORAGE_PREFIX = "debrix.update.optional.";

export function optionalUpdateIsDismissed(
  version: string,
  storage: Pick<Storage, "getItem">,
  nowMs = Date.now(),
): boolean {
  const value = storage.getItem(`${OPTIONAL_UPDATE_STORAGE_PREFIX}${version}`);
  if (value === "skip") return true;
  if (!value?.startsWith("remind:")) return false;
  const remindAt = Number(value.slice("remind:".length));
  return Number.isFinite(remindAt) && remindAt > nowMs;
}
