import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { type FormEvent, useState } from "react";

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
  AdminRecoveryCapabilitySchema,
} from "@/lib/contracts";

export const Route = createFileRoute("/forgot-password")({
  component: ForgotPasswordPage,
});

function ForgotPasswordPage() {
  const navigate = useNavigate();
  const [step, setStep] = useState<"request" | "verify">("request");
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const cooldown = useResendCooldown();

  async function requestRecovery(event?: FormEvent<HTMLFormElement>) {
    event?.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await adminApi("/auth/password-recovery/request", {
        method: "POST",
        mutation: true,
        schema: AdminEmailAcceptedSchema,
        body: { email },
      });
      setStep("verify");
      cooldown.start();
    } catch (caught) {
      setError(messageFor(caught, "The recovery email could not be requested."));
    } finally {
      setSubmitting(false);
    }
  }

  async function verifyRecovery(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      await adminApi("/auth/password-recovery/verify", {
        method: "POST",
        mutation: true,
        schema: AdminRecoveryCapabilitySchema,
        body: { email, code },
      });
      await navigate({ to: "/reset-password", replace: true });
    } catch (caught) {
      setError(messageFor(caught, "The recovery code could not be verified."));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <AuthPanel
      title="Recover admin access"
      description="Request a short-lived code or use the recovery link in the same email."
    >
      {step === "request" ? (
        <form className="stack-form" onSubmit={requestRecovery}>
          <EmailField value={email} onChange={setEmail} autoFocus />
          <p className="auth-helper">
            For privacy, the response is the same whether or not the address can
            recover an administrator account.
          </p>
          <AuthError message={error} />
          <button className="button button-primary" type="submit" disabled={submitting}>
            {submitting ? "Sending…" : "Send recovery email"}
          </button>
          <Link className="auth-link" to="/login">
            Back to sign in
          </Link>
        </form>
      ) : (
        <form className="stack-form" onSubmit={verifyRecovery}>
          <AuthStatus>
            If recovery is available, a code and link are on their way to{" "}
            <strong>{email}</strong>.
          </AuthStatus>
          <EmailCodeField value={code} onChange={setCode} />
          <AuthError message={error} />
          <button
            className="button button-primary"
            type="submit"
            disabled={submitting || code.length !== 6}
          >
            {submitting ? "Verifying…" : "Continue to reset"}
          </button>
          <div className="auth-secondary-actions">
            <button
              className="button button-ghost"
              type="button"
              disabled={submitting || cooldown.remaining > 0}
              onClick={() => void requestRecovery()}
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
                setStep("request");
                setCode("");
                setError(null);
              }}
            >
              Change email
            </button>
          </div>
        </form>
      )}
    </AuthPanel>
  );
}

function messageFor(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}
