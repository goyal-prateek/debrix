import { LockKeyhole } from "lucide-react";
import {
  type ChangeEvent,
  type ReactNode,
  useEffect,
  useState,
} from "react";

import { AuthGridBackground } from "@/components/auth-grid-background";

export function AuthPanel({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  return (
    <main className="login-page">
      <AuthGridBackground />
      <section className="login-panel" aria-labelledby="auth-title">
        <div className="login-brand" aria-label="Debrix Admin">
          <span className="brand-wordmark">debrix</span>
          <span className="environment-label">Admin</span>
        </div>
        <div className="login-heading">
          <span className="icon-tile" aria-hidden="true">
            <LockKeyhole size={20} />
          </span>
          <div>
            <h1 id="auth-title">{title}</h1>
            <p>{description}</p>
          </div>
        </div>
        {children}
      </section>
    </main>
  );
}

export function AuthModeSwitch({
  mode,
  onChange,
}: {
  mode: "password" | "email";
  onChange: (mode: "password" | "email") => void;
}) {
  return (
    <div className="auth-mode-switch" aria-label="Sign-in method">
      <button
        type="button"
        aria-pressed={mode === "password"}
        onClick={() => onChange("password")}
      >
        Password
      </button>
      <button
        type="button"
        aria-pressed={mode === "email"}
        onClick={() => onChange("email")}
      >
        Email code
      </button>
    </div>
  );
}

export function EmailCodeField({
  value,
  onChange,
  autoFocus = true,
}: {
  value: string;
  onChange: (value: string) => void;
  autoFocus?: boolean;
}) {
  function update(event: ChangeEvent<HTMLInputElement>) {
    onChange(event.currentTarget.value.replace(/\D/g, "").slice(0, 6));
  }

  return (
    <label>
      <span>Six-digit code</span>
      <input
        className="email-code-input"
        name="code"
        type="text"
        inputMode="numeric"
        autoComplete="one-time-code"
        pattern="[0-9]{6}"
        minLength={6}
        maxLength={6}
        value={value}
        onChange={update}
        required
        autoFocus={autoFocus}
        aria-describedby="email-code-help"
      />
      <small id="email-code-help" className="field-help">
        Enter the code exactly as shown in the email.
      </small>
    </label>
  );
}

export function EmailField({
  value,
  onChange,
  autoFocus = false,
}: {
  value: string;
  onChange: (value: string) => void;
  autoFocus?: boolean;
}) {
  return (
    <label>
      <span>Email</span>
      <input
        name="email"
        type="email"
        autoComplete="username"
        value={value}
        onChange={(event) => onChange(event.currentTarget.value)}
        required
        autoFocus={autoFocus}
      />
    </label>
  );
}

export function AuthError({ message }: { message: string | null }) {
  return message ? (
    <p className="form-error" role="alert">
      {message}
    </p>
  ) : null;
}

export function AuthStatus({ children }: { children: ReactNode }) {
  return (
    <p className="auth-status" role="status" aria-live="polite">
      {children}
    </p>
  );
}

export function useResendCooldown(seconds = 45) {
  const [remaining, setRemaining] = useState(0);

  useEffect(() => {
    if (remaining <= 0) return;
    const timer = window.setTimeout(
      () => setRemaining((value) => Math.max(0, value - 1)),
      1000,
    );
    return () => window.clearTimeout(timer);
  }, [remaining]);

  return {
    remaining,
    start: () => setRemaining(seconds),
  };
}
