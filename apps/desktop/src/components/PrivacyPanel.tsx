import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ShieldCheck, ShieldOff } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { sendTestCrashReport } from "../lib/crashReporting";
import type { AppSettings, ConsentState } from "../lib/types";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { cn } from "./ui/cn";

const PRIVACY_NOTICE_URL = "https://debrix.io/privacy";

type PrivacyChoicesProps = {
  consent: ConsentState;
  busy?: boolean;
  error?: string | null;
  status?: string | null;
  onChange: (consent: Exclude<ConsentState, "UNSET">) => void;
  crashConsent: ConsentState;
  crashTestBusy?: boolean;
  onCrashChange: (consent: Exclude<ConsentState, "UNSET">) => void;
  onOpenNotice: () => void;
  onSendTestCrash: () => void;
};

export function PrivacyChoices({
  consent,
  busy = false,
  error,
  status,
  onChange,
  crashConsent,
  crashTestBusy = false,
  onCrashChange,
  onOpenNotice,
  onSendTestCrash,
}: PrivacyChoicesProps) {
  return (
    <div className="space-y-6">
      <section
        aria-labelledby="analytics-consent-heading"
        className="rounded-lg border border-border bg-card p-5 shadow-low"
      >
        <div className="flex items-start gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
            <ShieldCheck size={19} strokeWidth={1.75} aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h3
              className="text-sm font-semibold text-foreground"
              id="analytics-consent-heading"
            >
              Anonymous product analytics
            </h3>
            <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
              Share coarse workflow milestones so Debrix can learn which parts
              of the debugger are useful. This never includes prompts,
              evidence, payloads, tool activity, trace or failure IDs, file
              paths, email, account data, or session replay.
            </p>
            <ul className="mt-3 grid gap-2 text-xs text-muted-foreground sm:grid-cols-2">
              <li>Closed event names and coarse outcome buckets only</li>
              <li>Random analytics-only identity; no person profile</li>
              <li>No click, screen, DOM, URL, or text capture</li>
              <li>Revoke at any time; queued work is invalidated</li>
            </ul>
            <div
              aria-label="Anonymous product analytics preference"
              className="mt-4 flex flex-wrap gap-2"
              role="group"
            >
              <Button
                aria-pressed={consent === "GRANTED"}
                disabled={busy}
                onClick={() => onChange("GRANTED")}
                variant="secondary"
              >
                {consent === "GRANTED" ? (
                  <Check size={14} aria-hidden />
                ) : null}
                Share anonymous usage
              </Button>
              <Button
                aria-pressed={consent === "DENIED"}
                disabled={busy}
                onClick={() => onChange("DENIED")}
                variant="secondary"
              >
                {consent === "DENIED" ? (
                  <Check size={14} aria-hidden />
                ) : (
                  <ShieldOff size={14} aria-hidden />
                )}
                Don&apos;t share
              </Button>
            </div>
          </div>
        </div>
      </section>

      <section
        aria-labelledby="crash-consent-heading"
        className="rounded-lg border border-border bg-card p-5 shadow-low"
      >
        <div className="flex items-start gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
            <ShieldCheck size={19} strokeWidth={1.75} aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h3
              className="text-sm font-semibold text-foreground"
              id="crash-consent-heading"
            >
              Sanitized crash reports
            </h3>
            <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
              Share stable error, component, and severity codes with the app
              version and coarse platform. Reports never include exception
              text, stack variables, breadcrumbs, requests, URLs, paths, user
              identity, diagnostics, prompts, evidence, payloads, or tool data.
            </p>
            <ul className="mt-3 grid gap-2 text-xs text-muted-foreground sm:grid-cols-2">
              <li>Separate consent; no account or analytics identity</li>
              <li>Fixed panic marker with no panic message or source path</li>
              <li>No automatic browser, console, network, or DOM capture</li>
              <li>Revoke at any time; queued reports are invalidated</li>
            </ul>
            <div
              aria-label="Sanitized crash reporting preference"
              className="mt-4 flex flex-wrap gap-2"
              role="group"
            >
              <Button
                aria-pressed={crashConsent === "GRANTED"}
                disabled={busy}
                onClick={() => onCrashChange("GRANTED")}
                variant="secondary"
              >
                {crashConsent === "GRANTED" ? (
                  <Check size={14} aria-hidden />
                ) : null}
                Share sanitized crashes
              </Button>
              <Button
                aria-pressed={crashConsent === "DENIED"}
                disabled={busy}
                onClick={() => onCrashChange("DENIED")}
                variant="secondary"
              >
                {crashConsent === "DENIED" ? (
                  <Check size={14} aria-hidden />
                ) : (
                  <ShieldOff size={14} aria-hidden />
                )}
                Don&apos;t share crashes
              </Button>
              {crashConsent === "GRANTED" ? (
                <Button
                  disabled={busy || crashTestBusy}
                  onClick={onSendTestCrash}
                  variant="ghost"
                >
                  {crashTestBusy
                    ? "Sending test report…"
                    : "Send test crash report"}
                </Button>
              ) : null}
            </div>
          </div>
        </div>
      </section>

      {error ? <StatusBanner tone="failure">{error}</StatusBanner> : null}
      {status ? (
        <StatusBanner aria-live="polite" tone="success">
          {status}
        </StatusBanner>
      ) : null}

      <div className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
        <Button onClick={onOpenNotice} size="sm" variant="ghost">
          Read the Debrix privacy notice
        </Button>
        <span>Privacy and support: gprateek015@gmail.com</span>
      </div>
    </div>
  );
}

export function PrivacyPanel() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [crashTestBusy, setCrashTestBusy] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setSettings(await invoke<AppSettings>("get_app_settings"));
      setError(null);
    } catch {
      setError("Privacy settings could not be loaded. No analytics was enabled.");
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const updateConsent = async (consent: "GRANTED" | "DENIED") => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const next = await invoke<AppSettings>(
        "set_product_analytics_consent",
        { consent },
      );
      setSettings(next);
      setStatus(
        consent === "GRANTED"
          ? "Anonymous product analytics is on."
          : "Anonymous product analytics is off and its prior identity was removed.",
      );
      window.dispatchEvent(new CustomEvent("debrix:privacy-changed"));
    } catch {
      setError("The preference was not saved. Analytics remains unchanged.");
    } finally {
      setBusy(false);
    }
  };

  const updateCrashConsent = async (consent: "GRANTED" | "DENIED") => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const next = await invoke<AppSettings>("set_crash_reporting_consent", {
        consent,
      });
      setSettings(next);
      setStatus(
        consent === "GRANTED"
          ? "Sanitized crash reporting is on."
          : "Sanitized crash reporting is off and queued reports were invalidated.",
      );
      window.dispatchEvent(new CustomEvent("debrix:privacy-changed"));
    } catch {
      setError("The preference was not saved. Crash reporting remains unchanged.");
    } finally {
      setBusy(false);
    }
  };

  const sendTest = async () => {
    setCrashTestBusy(true);
    setError(null);
    setStatus(null);
    try {
      const result = await sendTestCrashReport();
      if (result === "SENT") {
        setStatus(
          "The sanitized test report was accepted. It contained no local evidence or identity.",
        );
      } else if (result === "NOT_CONSENTED") {
        setError("Grant crash-report consent before sending a test report.");
      } else if (result === "PROVIDER_DISABLED") {
        setError(
          "Crash reporting is not configured in this build. No report was sent.",
        );
      } else {
        setError(
          "The test report could not be delivered. Debrix and local evidence are unaffected.",
        );
      }
    } catch {
      setError(
        "The test report could not be delivered. Debrix and local evidence are unaffected.",
      );
    } finally {
      setCrashTestBusy(false);
    }
  };

  return (
    <div className="h-full overflow-auto">
      <div className="mx-auto max-w-4xl px-6 py-6">
        <div className="mb-6 max-w-2xl">
          <p className="text-[10px] font-medium uppercase tracking-[0.16em] text-muted-foreground">
            Settings
          </p>
          <h2 className="mt-1 font-display text-2xl font-semibold tracking-tight text-foreground">
            Privacy
          </h2>
          <p className="mt-2 text-sm leading-relaxed text-muted-foreground">
            Debrix is local-first. Product telemetry is separate from your
            captured agent data and remains off until you choose otherwise.
          </p>
        </div>

        {settings ? (
          <PrivacyChoices
            busy={busy}
            consent={settings.productAnalyticsConsent ?? "UNSET"}
            crashConsent={settings.crashReportingConsent ?? "UNSET"}
            crashTestBusy={crashTestBusy}
            error={error}
            onChange={(consent) => void updateConsent(consent)}
            onCrashChange={(consent) => void updateCrashConsent(consent)}
            onOpenNotice={() => void openUrl(PRIVACY_NOTICE_URL)}
            onSendTestCrash={() => void sendTest()}
            status={status}
          />
        ) : (
          <StatusBanner
            className={cn(error && "border-danger-border")}
            tone={error ? "failure" : "info"}
          >
            {error ?? "Loading privacy settings…"}
          </StatusBanner>
        )}
      </div>
    </div>
  );
}
