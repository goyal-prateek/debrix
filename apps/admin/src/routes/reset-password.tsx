import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { type FormEvent, useState } from "react";

import { AuthError, AuthPanel } from "@/components/auth";
import { adminApi, ApiError } from "@/lib/api";
import { AdminSessionSchema, type AdminSession } from "@/lib/contracts";
import { validateNewAdminPassword } from "@/lib/password";
import { primeAdminSession } from "@/lib/session";

export const Route = createFileRoute("/reset-password")({
  component: ResetPasswordPage,
});

function ResetPasswordPage() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function completeReset(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);
    const form = new FormData(event.currentTarget);
    const password = String(form.get("password") ?? "");
    const confirmation = String(form.get("passwordConfirmation") ?? "");
    const validationError = validateNewAdminPassword(password, confirmation);
    if (validationError) {
      setError(validationError);
      return;
    }
    setSubmitting(true);
    try {
      const session = await adminApi<AdminSession>(
        "/auth/password-recovery/complete",
        {
          method: "POST",
          mutation: true,
          schema: AdminSessionSchema,
          body: { password },
        },
      );
      primeAdminSession(queryClient, session);
      await navigate({ to: "/invitations", replace: true });
    } catch (caught) {
      setError(
        caught instanceof ApiError
          ? caught.message
          : "The password could not be changed.",
      );
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <AuthPanel
      title="Choose a new password"
      description="Your verified recovery capability expires after ten minutes."
    >
      <form className="stack-form" onSubmit={completeReset}>
        <label>
          <span>New password</span>
          <input
            name="password"
            type="password"
            autoComplete="new-password"
            minLength={12}
            maxLength={128}
            required
            autoFocus
            aria-describedby="password-requirements"
          />
          <small id="password-requirements" className="field-help">
            Use 12–128 characters. Spaces are allowed.
          </small>
        </label>
        <label>
          <span>Confirm new password</span>
          <input
            name="passwordConfirmation"
            type="password"
            autoComplete="new-password"
            minLength={12}
            maxLength={128}
            required
          />
        </label>
        <AuthError message={error} />
        <button
          className="button button-primary"
          type="submit"
          disabled={submitting}
        >
          {submitting ? "Changing password…" : "Change password and sign in"}
        </button>
        <Link className="auth-link" to="/forgot-password">
          Request a new recovery email
        </Link>
      </form>
    </AuthPanel>
  );
}
