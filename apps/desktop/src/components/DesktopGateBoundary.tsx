import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  type FormEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useState,
} from "react";
import { DesktopPolicyBoundary } from "./DesktopPolicyBoundary";

export type DesktopAuthStatus =
  | "BYPASSED"
  | "SIGNED_OUT"
  | "AUTHENTICATING"
  | "AUTHENTICATED"
  | "DEGRADED";

export interface DesktopAuthError {
  code: string;
  message: string;
  requestId?: string | null;
  retryable: boolean;
}

export interface DesktopAuthSnapshot {
  status: DesktopAuthStatus;
  accountId?: string | null;
  installationId?: string | null;
  accessExpiresAt?: string | null;
  sessionExpiresAt?: string | null;
  lastError?: DesktopAuthError | null;
}

type StartupRecoveryStatus =
  | "HEALTHY"
  | "DEGRADED"
  | "RECOVERY_REQUIRED"
  | "RESTART_REQUIRED";

export interface StartupRecoverySnapshot {
  status: StartupRecoveryStatus;
  code?: string | null;
  message: string;
  backupAvailable: boolean;
  backupAgeSeconds?: number | null;
  backupBytes?: number | null;
  sourcePreserved: boolean;
}

interface StartupRecoveryDiagnostics {
  appVersion: string;
  osVersion: string;
  storageStatus: StartupRecoveryStatus;
  storageCode?: string | null;
  backupAvailable: boolean;
  backupAgeSeconds?: number | null;
  gateStatus: string;
  authStatus: string;
  updatePolicy?: string | null;
  policyAgeSeconds?: number | null;
}

interface RecoveryBackupInspection {
  status: "VERIFIED";
  ageSeconds: number;
  bytes: number;
}

interface RequestCodeResponse {
  accepted: boolean;
  retryAfterSeconds: number;
}

type LoginStep = "email" | "code";

function safeAuthError(error: unknown): DesktopAuthError {
  if (
    error &&
    typeof error === "object" &&
    "code" in error &&
    typeof error.code === "string" &&
    "message" in error &&
    typeof error.message === "string"
  ) {
    return {
      code: error.code.slice(0, 64),
      message: error.message.slice(0, 512),
      requestId:
        "requestId" in error && typeof error.requestId === "string"
          ? error.requestId
          : null,
      retryable:
        "retryable" in error && typeof error.retryable === "boolean"
          ? error.retryable
          : false,
    };
  }
  return {
    code: "DESKTOP_AUTH_ERROR",
    message: "Debrix could not complete sign-in safely.",
    retryable: false,
  };
}

interface DesktopLoginProps {
  snapshot: DesktopAuthSnapshot;
  onAuthenticated: (snapshot: DesktopAuthSnapshot) => void;
}

export function DesktopLogin({
  snapshot,
  onAuthenticated,
}: DesktopLoginProps) {
  const [step, setStep] = useState<LoginStep>("email");
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [handoffCode, setHandoffCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DesktopAuthError | null>(
    snapshot.lastError ?? null,
  );
  const [retryAfterSeconds, setRetryAfterSeconds] = useState(0);

  const requestCode = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const response = await invoke<RequestCodeResponse>(
        "request_desktop_login_code",
        { email: email.trim() },
      );
      if (!response.accepted) {
        throw new Error("Code request was not accepted.");
      }
      setRetryAfterSeconds(response.retryAfterSeconds);
      setStep("code");
    } catch (caught) {
      setError(safeAuthError(caught));
    } finally {
      setBusy(false);
    }
  };

  const verifyCode = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<DesktopAuthSnapshot>(
        "verify_desktop_login_code",
        {
          email: email.trim(),
          code: code.trim(),
        },
      );
      onAuthenticated(next);
    } catch (caught) {
      setError(safeAuthError(caught));
    } finally {
      setBusy(false);
    }
  };

  const redeemHandoff = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<DesktopAuthSnapshot>(
        "redeem_desktop_handoff_code",
        { code: handoffCode.trim() },
      );
      setHandoffCode("");
      onAuthenticated(next);
    } catch (caught) {
      setError(safeAuthError(caught));
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="flex h-full items-center justify-center bg-background px-6">
      <section
        aria-labelledby="desktop-login-title"
        className="w-full max-w-md rounded-lg border border-border bg-panel p-7 shadow-sm"
      >
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.18em] text-muted-foreground">
          Private Gate cohort
        </p>
        <h1
          id="desktop-login-title"
          className="text-xl font-semibold text-foreground"
        >
          Sign in to Debrix
        </h1>
        <p className="mt-2 text-sm leading-6 text-muted-foreground">
          Access is limited to invited accounts. Your local traces and evidence
          stay on this Mac.
        </p>

        <div className="mt-5 rounded border border-border bg-muted/30 p-4">
          <p className="text-sm font-medium text-foreground">
            Installing from a new invitation?
          </p>
          <p className="mt-1 text-sm leading-6 text-muted-foreground">
            Return to the invitation page, verify your email there, then choose
            <span className="font-medium text-foreground">
              {" "}Open signed in
            </span>
            . The email form below is for an account you already verified.
          </p>
        </div>

        <h2 className="mt-6 text-sm font-semibold text-foreground">
          Already verified?
        </h2>
        {step === "email" ? (
          <form className="mt-4 space-y-4" onSubmit={requestCode}>
            <div>
              <label
                className="mb-1.5 block text-sm font-medium text-foreground"
                htmlFor="desktop-auth-email"
              >
                Verified account email
              </label>
              <input
                autoComplete="email"
                autoFocus
                className="w-full rounded border border-border bg-background px-3 py-2 text-sm text-foreground"
                disabled={busy}
                id="desktop-auth-email"
                inputMode="email"
                onChange={(event) => setEmail(event.target.value)}
                required
                type="email"
                value={email}
              />
            </div>
            <button
              className="w-full rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:cursor-not-allowed disabled:opacity-50"
              disabled={busy || email.trim().length === 0}
              type="submit"
            >
              {busy ? "Requesting code…" : "Email me a code"}
            </button>
          </form>
        ) : (
          <form className="mt-6 space-y-4" onSubmit={verifyCode}>
            <div>
              <label
                className="mb-1.5 block text-sm font-medium text-foreground"
                htmlFor="desktop-auth-code"
              >
                Six-digit code
              </label>
              <input
                autoComplete="one-time-code"
                autoFocus
                className="w-full rounded border border-border bg-background px-3 py-2 font-mono text-lg tracking-[0.3em] text-foreground"
                disabled={busy}
                id="desktop-auth-code"
                inputMode="numeric"
                maxLength={6}
                onChange={(event) =>
                  setCode(event.target.value.replace(/\D/g, "").slice(0, 6))
                }
                pattern="[0-9]{6}"
                required
                value={code}
              />
            </div>
            <p className="text-xs leading-5 text-muted-foreground">
              If the address is invited, a code has been sent. You can request
              another after {retryAfterSeconds} seconds.
            </p>
            <button
              className="w-full rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:cursor-not-allowed disabled:opacity-50"
              disabled={busy || code.length !== 6}
              type="submit"
            >
              {busy ? "Verifying…" : "Verify and continue"}
            </button>
            <button
              className="w-full rounded border border-border px-4 py-2 text-sm text-muted-foreground"
              disabled={busy}
              onClick={() => {
                setCode("");
                setError(null);
                setStep("email");
              }}
              type="button"
            >
              Use another email
            </button>
          </form>
        )}

        {error ? (
          <div
            aria-live="polite"
            className="mt-4 rounded border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-foreground"
            role="alert"
          >
            <p>{error.message}</p>
            {error.requestId ? (
              <p className="mt-1 font-mono text-[11px] text-muted-foreground">
                Request {error.requestId}
              </p>
            ) : null}
          </div>
        ) : null}

        <details className="mt-6 border-t border-border pt-5">
          <summary className="cursor-pointer text-sm font-medium text-foreground">
            I have a one-time handoff code
          </summary>
          <form className="mt-4 space-y-3" onSubmit={redeemHandoff}>
            <label
              className="block text-sm font-medium text-foreground"
              htmlFor="desktop-auth-handoff"
            >
              Private handoff code
            </label>
            <input
              autoComplete="off"
              className="w-full rounded border border-border bg-background px-3 py-2 font-mono text-sm text-foreground"
              disabled={busy}
              id="desktop-auth-handoff"
              maxLength={128}
              minLength={43}
              onChange={(event) =>
                setHandoffCode(
                  event.target.value.replace(/[^A-Za-z0-9_-]/g, "").slice(0, 128),
                )
              }
              required
              spellCheck={false}
              type="text"
              value={handoffCode}
            />
            <button
              className="w-full rounded border border-border px-4 py-2 text-sm font-semibold text-foreground disabled:cursor-not-allowed disabled:opacity-50"
              disabled={busy || handoffCode.length < 43}
              type="submit"
            >
              {busy ? "Opening session…" : "Redeem handoff"}
            </button>
          </form>
        </details>
      </section>
    </main>
  );
}

interface DesktopGateBoundaryProps {
  children: ReactNode;
}

export function DesktopStartupRecovery({
  initial,
}: {
  initial: StartupRecoverySnapshot;
}) {
  const [snapshot, setSnapshot] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [diagnostics, setDiagnostics] =
    useState<StartupRecoveryDiagnostics | null>(null);
  const [backupInspection, setBackupInspection] =
    useState<RecoveryBackupInspection | null>(null);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch {
      setError(
        "The recovery action did not complete. Your existing local data remains preserved.",
      );
    } finally {
      setBusy(false);
    }
  };

  const restore = () =>
    run(async () => {
      setSnapshot(
        await invoke<StartupRecoverySnapshot>(
          "restore_latest_recovery_backup",
        ),
      );
    });
  const restart = () =>
    run(async () => {
      await invoke("restart_desktop_after_recovery");
    });
  const reveal = () =>
    run(async () => {
      await invoke("reveal_desktop_data_folder");
    });
  const inspect = () =>
    run(async () => {
      setDiagnostics(
        await invoke<StartupRecoveryDiagnostics>(
          "get_desktop_recovery_diagnostics",
        ),
      );
    });
  const inspectBackup = () =>
    run(async () => {
      setBackupInspection(
        await invoke<RecoveryBackupInspection>(
          "inspect_latest_recovery_backup",
        ),
      );
    });
  const signOut = () =>
    run(async () => {
      await invoke("logout_desktop_session");
    });
  const exportDiagnostics = () =>
    run(async () => {
      const result = await invoke<{
        report: StartupRecoveryDiagnostics;
        receipt: { id: string };
      }>("export_desktop_recovery_diagnostics");
      const blob = new Blob([JSON.stringify(result.report, null, 2)], {
        type: "application/json",
      });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = `debrix-recovery-${result.receipt.id}.json`;
      anchor.click();
      URL.revokeObjectURL(url);
    });

  const restartRequired = snapshot.status === "RESTART_REQUIRED";

  return (
    <main className="flex h-full items-center justify-center overflow-y-auto bg-background px-6 py-8">
      <section
        aria-labelledby="startup-recovery-title"
        className="w-full max-w-2xl rounded-lg border border-warning/40 bg-panel p-7 shadow-sm"
      >
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.18em] text-warning">
          Recovery-only mode
        </p>
        <h1
          className="text-xl font-semibold text-foreground"
          id="startup-recovery-title"
        >
          {restartRequired
            ? "Restart to reopen local evidence"
            : "Local evidence needs recovery"}
        </h1>
        <p className="mt-2 text-sm leading-6 text-muted-foreground">
          {snapshot.message} Debrix has not opened an empty workspace, started
          ingestion, or swept any payload objects.
        </p>
        <dl className="mt-4 grid gap-2 rounded border border-border bg-background p-3 text-xs sm:grid-cols-2">
          <div>
            <dt className="text-muted-foreground">Stable code</dt>
            <dd className="font-mono text-foreground">
              {snapshot.code ?? "RECOVERY_REQUIRED"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Failed source</dt>
            <dd className="text-foreground">
              {snapshot.sourcePreserved ? "Preserved" : "Unavailable"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Verified backup</dt>
            <dd className="text-foreground">
              {snapshot.backupAvailable ? "Available" : "Not available"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Normal product UI</dt>
            <dd className="text-foreground">Blocked until a healthy restart</dd>
          </div>
        </dl>
        {error ? (
          <div
            aria-live="polite"
            className="mt-4 rounded border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-foreground"
            role="alert"
          >
            {error}
          </div>
        ) : null}
        <div className="mt-6 grid gap-2 sm:grid-cols-2">
          {restartRequired ? (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restart()}
              type="button"
            >
              Restart Debrix
            </button>
          ) : snapshot.backupAvailable ? (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restore()}
              type="button"
            >
              Restore verified backup
            </button>
          ) : (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restart()}
              type="button"
            >
              Restart and retry
            </button>
          )}
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void reveal()}
            type="button"
          >
            Open local data folder
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void inspect()}
            type="button"
          >
            View sanitized diagnostics
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy || !snapshot.backupAvailable}
            onClick={() => void inspectBackup()}
            type="button"
          >
            Verify recovery backup
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void exportDiagnostics()}
            type="button"
          >
            Export recovery report
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void restart()}
            type="button"
          >
            Restart and retry source
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void signOut()}
            type="button"
          >
            Sign out on this Mac
          </button>
        </div>
        {backupInspection ? (
          <p
            className="mt-4 rounded border border-verify/40 bg-success-bg px-3 py-2 text-sm text-success-fg"
            role="status"
          >
            Recovery backup verified · {backupInspection.bytes} bytes ·{" "}
            {backupInspection.ageSeconds}s old
          </p>
        ) : null}
        {diagnostics ? (
          <pre className="mt-4 max-h-64 overflow-auto rounded bg-background p-3 text-xs text-foreground">
            {JSON.stringify(diagnostics, null, 2)}
          </pre>
        ) : null}
        <p className="mt-5 text-xs leading-5 text-muted-foreground">
          Restoring first verifies the backup, then moves the failed database
          and sidecar files into quarantine. It never overwrites the failed
          source in place.
        </p>
      </section>
    </main>
  );
}

function StorageHealthShell({
  storage,
  children,
}: {
  storage: StartupRecoverySnapshot;
  children: ReactNode;
}) {
  if (storage.status !== "DEGRADED") return children;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <aside
        className="border-b border-warning/40 bg-warning/10 px-4 py-2 text-xs text-foreground"
        role="status"
      >
        <strong>Recovery backup needs attention.</strong> {storage.message}{" "}
        <span className="font-mono">{storage.code}</span>
      </aside>
      <div className="min-h-0 flex-1">{children}</div>
    </div>
  );
}

export function DesktopGateBoundary({
  children,
}: DesktopGateBoundaryProps) {
  const [storage, setStorage] = useState<StartupRecoverySnapshot | null>(null);
  const [snapshot, setSnapshot] = useState<DesktopAuthSnapshot | null>(null);

  const loadSnapshot = useCallback(async () => {
    try {
      setSnapshot(
        await invoke<DesktopAuthSnapshot>("get_desktop_auth_snapshot"),
      );
    } catch (caught) {
      setSnapshot({
        status: "DEGRADED",
        lastError: safeAuthError(caught),
      });
    }
  }, []);

  useEffect(() => {
    void invoke<StartupRecoverySnapshot>("get_startup_recovery_snapshot")
      .then(setStorage)
      .catch(() =>
        setStorage({
          status: "RECOVERY_REQUIRED",
          code: "RECOVERY_STATUS_UNAVAILABLE",
          message: "Debrix could not verify local evidence startup state.",
          backupAvailable: false,
          sourcePreserved: true,
        }),
      );
  }, []);

  useEffect(() => {
    void loadSnapshot();
  }, [loadSnapshot]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<DesktopAuthSnapshot>("desktop-auth-changed", (event) => {
      setSnapshot(event.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (snapshot?.status !== "AUTHENTICATED") return;
    const interval = window.setInterval(() => {
      void invoke<DesktopAuthSnapshot>("refresh_desktop_session")
        .then(setSnapshot)
        .catch(() => loadSnapshot());
    }, 10 * 60 * 1000);
    return () => window.clearInterval(interval);
  }, [loadSnapshot, snapshot?.status]);

  if (!storage) {
    return (
      <main
        aria-busy="true"
        className="flex h-full items-center justify-center bg-background text-sm text-muted-foreground"
      >
        Checking local evidence…
      </main>
    );
  }

  if (
    storage.status === "RECOVERY_REQUIRED" ||
    storage.status === "RESTART_REQUIRED"
  ) {
    return <DesktopStartupRecovery initial={storage} />;
  }

  if (!snapshot || snapshot.status === "AUTHENTICATING") {
    return (
      <main
        aria-busy="true"
        className="flex h-full items-center justify-center bg-background text-sm text-muted-foreground"
      >
        Checking Debrix access…
      </main>
    );
  }

  if (snapshot.status === "BYPASSED") {
    return (
      <StorageHealthShell storage={storage}>{children}</StorageHealthShell>
    );
  }
  if (
    snapshot.status === "AUTHENTICATED" ||
    (snapshot.status === "DEGRADED" && Boolean(snapshot.accountId))
  ) {
    return (
      <StorageHealthShell storage={storage}>
        <DesktopPolicyBoundary
          authSnapshot={snapshot}
          onAuthChanged={setSnapshot}
        >
          {children}
        </DesktopPolicyBoundary>
      </StorageHealthShell>
    );
  }

  return (
    <StorageHealthShell storage={storage}>
      <DesktopLogin
        onAuthenticated={(next) => setSnapshot(next)}
        snapshot={snapshot}
      />
    </StorageHealthShell>
  );
}
