import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { type FormEvent, useEffect, useState } from "react";

import { AuthError, AuthPanel } from "@/components/auth";
import { adminApi, ApiError } from "@/lib/api";
import {
  authProofCaptureFailed,
  clearAdminAuthProof,
  peekAdminAuthProof,
} from "@/lib/auth-proof";
import {
  AdminRecoveryCapabilitySchema,
  AdminSessionSchema,
  type AdminSession,
} from "@/lib/contracts";
import { primeAdminSession } from "@/lib/session";

export const Route = createFileRoute("/auth/confirm")({
  component: ConfirmEmailLinkPage,
});

function ConfirmEmailLinkPage() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [proof, setProof] = useState(() => peekAdminAuthProof());
  const [initialFlow] = useState(() => proof?.flow);
  const [captureFailed] = useState(() => authProofCaptureFailed());
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    clearAdminAuthProof();
    return clearAdminAuthProof;
  }, []);

  async function continueWithLink(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!proof) return;
    setError(null);
    setSubmitting(true);
    try {
      const body = {
        flow: proof.flow,
        ...(proof.kind === "TOKEN_HASH"
          ? { tokenHash: proof.value }
          : { providerProof: proof.value }),
      };
      if (proof.flow !== "PASSWORD_RECOVERY") {
        const session = await adminApi<AdminSession>(
          "/auth/email-link/verify",
          {
            method: "POST",
            mutation: true,
            schema: AdminSessionSchema,
            body,
          },
        );
        primeAdminSession(queryClient, session);
      } else {
        await adminApi("/auth/email-link/verify", {
          method: "POST",
          mutation: true,
          schema: AdminRecoveryCapabilitySchema,
          body,
        });
      }
      clearAdminAuthProof();
      if (proof.flow !== "PASSWORD_RECOVERY") {
        await navigate({ to: "/invitations", replace: true });
      } else {
        await navigate({ to: "/reset-password", replace: true });
      }
    } catch (caught) {
      setError(
        caught instanceof ApiError
          ? caught.message
          : "The email link could not be verified.",
      );
      if (!(caught instanceof ApiError) || !caught.retryable) {
        clearAdminAuthProof();
        setProof(null);
      }
    } finally {
      setSubmitting(false);
    }
  }

  const purpose =
    proof?.flow === "PASSWORD_RECOVERY"
      ? "continue to password reset"
      : proof?.flow === "ADMIN_INVITE"
        ? "activate administrator access"
        : "sign in to cohort operations";

  return (
    <AuthPanel
      title="Confirm email link"
      description="Email links are redeemed only after your explicit confirmation."
    >
      {proof ? (
        <form className="stack-form" onSubmit={continueWithLink}>
          <p className="auth-confirmation-copy">
            Continue to {purpose}. This link is short-lived and can be used only
            once.
          </p>
          <AuthError message={error} />
          <button
            className="button button-primary"
            type="submit"
            disabled={submitting}
          >
            {submitting ? "Confirming…" : "Continue"}
          </button>
          <Link className="auth-link" to="/login">
            Cancel and return to sign in
          </Link>
        </form>
      ) : (
        <div className="stack-form">
          <p className="form-error" role="alert">
            {captureFailed
              ? "This confirmation link is malformed or incomplete."
              : (error ??
                "This confirmation link is missing, expired, or already used.")}
          </p>
          <Link
            className="button button-primary"
            to={
              captureFailed ||
              initialFlow === "SIGN_IN" ||
              initialFlow === "ADMIN_INVITE"
                ? "/login"
                : "/forgot-password"
            }
          >
            {captureFailed ||
            initialFlow === "SIGN_IN" ||
            initialFlow === "ADMIN_INVITE"
              ? "Return to sign in"
              : "Request a new recovery email"}
          </Link>
        </div>
      )}
    </AuthPanel>
  );
}
