import { useQueryClient } from "@tanstack/react-query";
import {
  createFileRoute,
  Link,
  redirect,
  useNavigate,
} from "@tanstack/react-router";
import { KeyRound, Mail } from "lucide-react";
import { type FormEvent, type KeyboardEvent, useState } from "react";
import { z } from "zod";

import {
  AuthError,
  AuthPanel,
  AuthStatus,
  EmailCodeField,
  EmailField,
  useResendCooldown,
} from "@/components/auth";
import { adminApi, ApiError } from "@/lib/api";
import {
  AdminEmailAcceptedSchema,
  AdminSessionSchema,
  type AdminSession,
} from "@/lib/contracts";
import {
  primeAdminSession,
  safeInternalRedirect,
  sessionIfAvailable,
} from "@/lib/session";

const loginSearchSchema = z.object({
  redirect: z.string().optional().catch(undefined),
});

export const Route = createFileRoute("/login")({
  validateSearch: loginSearchSchema,
  beforeLoad: async ({ context, search }) => {
    const session = await sessionIfAvailable(context.queryClient);
    if (session) {
      throw redirect({ href: safeInternalRedirect(search.redirect) });
    }
  },
  component: LoginPage,
});

function LoginPage() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const search = Route.useSearch();
  const [mode, setMode] = useState<"password" | "email">("password");
  const [emailStep, setEmailStep] = useState<"request" | "verify">("request");
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const cooldown = useResendCooldown();

  function changeMode(nextMode: "password" | "email") {
    setMode(nextMode);
    setEmailStep("request");
    setCode("");
    setError(null);
  }

  function submitFormOnEnter(event: KeyboardEvent<HTMLFormElement>) {
    if (
      event.key !== "Enter" ||
      event.nativeEvent.isComposing ||
      !(event.target instanceof HTMLInputElement)
    ) {
      return;
    }

    event.preventDefault();
    if (!submitting) {
      event.currentTarget.requestSubmit();
    }
  }

  async function submitPassword(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    const form = new FormData(event.currentTarget);
    try {
      const session = await adminApi<AdminSession>("/auth/login", {
        method: "POST",
        mutation: true,
        schema: AdminSessionSchema,
        body: {
          email: form.get("email"),
          password: form.get("password"),
        },
      });
      primeAdminSession(queryClient, session);
      await finishSignIn();
    } catch (caught) {
      setError(messageFor(caught, "Admin sign-in could not be completed."));
    } finally {
      setSubmitting(false);
    }
  }

  async function requestEmailCode(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    await sendEmailCode();
  }

  async function sendEmailCode() {
    setError(null);
    setSubmitting(true);
    try {
      await adminApi("/auth/email-sign-in/request", {
        method: "POST",
        mutation: true,
        schema: AdminEmailAcceptedSchema,
        body: { email },
      });
      setEmailStep("verify");
      cooldown.start();
    } catch (caught) {
      setError(messageFor(caught, "The sign-in email could not be requested."));
    } finally {
      setSubmitting(false);
    }
  }

  async function verifyEmailCode(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const session = await adminApi<AdminSession>(
        "/auth/email-sign-in/verify",
        {
          method: "POST",
          mutation: true,
          schema: AdminSessionSchema,
          body: { email, code },
        },
      );
      primeAdminSession(queryClient, session);
      await finishSignIn();
    } catch (caught) {
      setError(messageFor(caught, "The email code could not be verified."));
    } finally {
      setSubmitting(false);
    }
  }

  async function finishSignIn() {
    await navigate({
      href: safeInternalRedirect(search.redirect),
      replace: true,
    });
  }

  return (
    <AuthPanel
      title="Sign in to Debrix"
      description="Use your administrator account to continue."
    >
      {mode === "password" ? (
        <form
          className="stack-form"
          onSubmit={submitPassword}
          onKeyDown={submitFormOnEnter}
        >
          <EmailField value={email} onChange={setEmail} autoFocus />
          <label>
            <span>Password</span>
            <input
              name="password"
              type="password"
              autoComplete="current-password"
              required
            />
          </label>
          <AuthError message={error} />
          <button
            className="button button-primary"
            type="submit"
            disabled={submitting}
          >
            {submitting ? "Verifying…" : "Sign in"}
          </button>
          <Link className="auth-link" to="/forgot-password">
            Forgot password?
          </Link>
          <div className="auth-method-divider" aria-hidden="true">
            <span>or</span>
          </div>
          <button
            className="button auth-method-button"
            type="button"
            disabled={submitting}
            onClick={() => changeMode("email")}
          >
            <Mail size={16} aria-hidden="true" />
            Email me a sign-in code
          </button>
        </form>
      ) : emailStep === "request" ? (
        <form
          className="stack-form"
          onSubmit={requestEmailCode}
          onKeyDown={submitFormOnEnter}
        >
          <EmailField value={email} onChange={setEmail} autoFocus />
          <p className="auth-helper">
            No password needed. We’ll email a six-digit code and a secure
            sign-in link.
          </p>
          <AuthError message={error} />
          <button
            className="button button-primary"
            type="submit"
            disabled={submitting}
          >
            {submitting ? "Sending…" : "Send me a sign-in code"}
          </button>
          <button
            className="button button-ghost auth-method-switch"
            type="button"
            disabled={submitting}
            onClick={() => changeMode("password")}
          >
            <KeyRound size={16} aria-hidden="true" />
            Use password instead
          </button>
        </form>
      ) : (
        <form
          className="stack-form"
          onSubmit={verifyEmailCode}
          onKeyDown={submitFormOnEnter}
        >
          <AuthStatus>
            If this address can sign in, a code and link are on their way to{" "}
            <strong>{email}</strong>.
          </AuthStatus>
          <EmailCodeField value={code} onChange={setCode} />
          <AuthError message={error} />
          <button
            className="button button-primary"
            type="submit"
            disabled={submitting || code.length !== 6}
          >
            {submitting ? "Verifying…" : "Verify code"}
          </button>
          <div className="auth-secondary-actions">
            <button
              className="button button-ghost"
              type="button"
              disabled={submitting || cooldown.remaining > 0}
              onClick={() => void sendEmailCode()}
            >
              {cooldown.remaining > 0
                ? `Resend in ${cooldown.remaining}s`
                : "Resend email"}
            </button>
            <button
              className="button button-ghost"
              type="button"
              disabled={submitting}
              onClick={() => {
                setEmailStep("request");
                setCode("");
                setError(null);
              }}
            >
              Change email
            </button>
          </div>
          <button
            className="button button-ghost auth-method-switch"
            type="button"
            disabled={submitting}
            onClick={() => changeMode("password")}
          >
            <KeyRound size={16} aria-hidden="true" />
            Use password instead
          </button>
        </form>
      )}
      <p className="login-footnote">
        Access is restricted to accounts with the <code>debrix-admin</code>{" "}
        role.
      </p>
    </AuthPanel>
  );
}

function messageFor(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}
