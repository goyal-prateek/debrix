import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { LockKeyhole } from "lucide-react";
import { type FormEvent, useState } from "react";
import { z } from "zod";

import { adminApi, ApiError } from "@/lib/api";
import { AdminSessionSchema, type AdminSession } from "@/lib/contracts";
import { safeInternalRedirect, sessionIfAvailable } from "@/lib/session";

const loginSearchSchema = z.object({
  redirect: z.string().optional().catch(undefined),
});

export const Route = createFileRoute("/login")({
  validateSearch: loginSearchSchema,
  beforeLoad: async ({ search }) => {
    const session = await sessionIfAvailable();
    if (session) {
      throw redirect({ href: safeInternalRedirect(search.redirect) });
    }
  },
  component: LoginPage,
});

function LoginPage() {
  const navigate = useNavigate();
  const search = Route.useSearch();
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError(null);
    setSubmitting(true);
    const form = new FormData(event.currentTarget);
    try {
      await adminApi<AdminSession>("/auth/login", {
        method: "POST",
        mutation: true,
        schema: AdminSessionSchema,
        body: {
          email: form.get("email"),
          password: form.get("password"),
        },
      });
      await navigate({ href: safeInternalRedirect(search.redirect), replace: true });
    } catch (caught) {
      setError(
        caught instanceof ApiError
          ? caught.message
          : "Admin sign-in could not be completed.",
      );
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <main className="login-page">
      <section className="login-panel" aria-labelledby="login-title">
        <div className="login-brand" aria-label="Debrix Admin">
          <span className="brand-wordmark">debrix</span>
          <span className="environment-label">Admin</span>
        </div>
        <div className="login-heading">
          <span className="icon-tile" aria-hidden="true">
            <LockKeyhole size={20} />
          </span>
          <div>
            <h1 id="login-title">Cohort operations</h1>
            <p>Sign in with your Debrix administrator account.</p>
          </div>
        </div>
        <form className="stack-form" onSubmit={submit}>
          <label>
            <span>Email</span>
            <input
              name="email"
              type="email"
              autoComplete="username"
              required
              autoFocus
            />
          </label>
          <label>
            <span>Password</span>
            <input
              name="password"
              type="password"
              autoComplete="current-password"
              required
            />
          </label>
          {error ? (
            <p className="form-error" role="alert">
              {error}
            </p>
          ) : null}
          <button className="button button-primary" type="submit" disabled={submitting}>
            {submitting ? "Verifying…" : "Sign in"}
          </button>
        </form>
        <p className="login-footnote">
          Access is restricted to accounts with the <code>debrix-admin</code> role.
        </p>
      </section>
    </main>
  );
}
