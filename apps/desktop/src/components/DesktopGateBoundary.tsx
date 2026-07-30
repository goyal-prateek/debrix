import { invoke } from "@tauri-apps/api/core";
import {
  type FormEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useState,
} from "react";
import { captureProductEvent } from "../lib/productAnalytics";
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
      void captureProductEvent({
        event: "AUTH_COMPLETED",
        route: "AUTH",
        outcome: "SUCCEEDED",
      }).catch(() => undefined);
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

        {step === "email" ? (
          <form className="mt-6 space-y-4" onSubmit={requestCode}>
            <div>
              <label
                className="mb-1.5 block text-sm font-medium text-foreground"
                htmlFor="desktop-auth-email"
              >
                Invited email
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
      </section>
    </main>
  );
}

interface DesktopGateBoundaryProps {
  children: ReactNode;
}

export function DesktopGateBoundary({
  children,
}: DesktopGateBoundaryProps) {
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
    void loadSnapshot();
  }, [loadSnapshot]);

  useEffect(() => {
    if (snapshot?.status !== "AUTHENTICATED") return;
    const interval = window.setInterval(() => {
      void invoke<DesktopAuthSnapshot>("refresh_desktop_session")
        .then(setSnapshot)
        .catch(() => loadSnapshot());
    }, 10 * 60 * 1000);
    return () => window.clearInterval(interval);
  }, [loadSnapshot, snapshot?.status]);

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
    return children;
  }
  if (
    snapshot.status === "AUTHENTICATED" ||
    (snapshot.status === "DEGRADED" && Boolean(snapshot.accountId))
  ) {
    return (
      <DesktopPolicyBoundary
        authSnapshot={snapshot}
        onAuthChanged={setSnapshot}
      >
        {children}
      </DesktopPolicyBoundary>
    );
  }

  return (
    <DesktopLogin
      onAuthenticated={(next) => setSnapshot(next)}
      snapshot={snapshot}
    />
  );
}
