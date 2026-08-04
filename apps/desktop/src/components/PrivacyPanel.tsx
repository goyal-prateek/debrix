import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ShieldCheck, ShieldOff } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { sendTestCrashReport } from "../lib/crashReporting";
import type { AppSettings } from "../lib/types";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";
import { cn } from "./ui/cn";

const PRIVACY_NOTICE_URL = "https://debrix.io/privacy";

type PrivacyChoicesProps = {
  analyticsEnabled: boolean;
  busy?: boolean;
  error?: string | null;
  status?: string | null;
  onAnalyticsChange: (enabled: boolean) => void;
  crashEnabled: boolean;
  crashTestBusy?: boolean;
  onCrashChange: (enabled: boolean) => void;
  onOpenNotice: () => void;
  onSendTestCrash: () => void;
};

export function PrivacyChoices({
  analyticsEnabled,
  busy = false,
  error,
  status,
  onAnalyticsChange,
  crashEnabled,
  crashTestBusy = false,
  onCrashChange,
  onOpenNotice,
  onSendTestCrash,
}: PrivacyChoicesProps) {
  return (
    <div className="space-y-6">
      <section
        aria-labelledby="analytics-preference-heading"
        className="rounded-lg border border-border bg-card p-5 shadow-low"
      >
        <div className="flex items-start gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
            <ShieldCheck size={19} strokeWidth={1.75} aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h3
              className="text-sm font-semibold text-foreground"
              id="analytics-preference-heading"
            >
              Product analytics
            </h3>
            <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
              Debrix measures trace ingestion and the Failure lifecycle so we
              can improve the product. Events use your Gate account ID; email
              is set on the analytics person, and reviewed Failure events can
              include the exact Failure ID.
            </p>
            <ul className="mt-3 grid gap-2 text-xs text-muted-foreground sm:grid-cols-2">
              <li>Exact counts for traces, Failures, and experiment attempts</li>
              <li>Account identity and email; signed-out activity stays unattributed</li>
              <li>No click, screen, DOM, URL, or text capture</li>
              <li>No prompts, payloads, trace/span IDs, paths, or free-form errors</li>
            </ul>
            <div
              aria-label="Product analytics preference"
              className="mt-4 flex flex-wrap gap-2"
              role="group"
            >
              <Button
                aria-pressed={analyticsEnabled}
                disabled={busy}
                onClick={() => onAnalyticsChange(true)}
                variant="secondary"
              >
                {analyticsEnabled ? (
                  <Check size={14} aria-hidden />
                ) : null}
                Analytics on
              </Button>
              <Button
                aria-pressed={!analyticsEnabled}
                disabled={busy}
                onClick={() => onAnalyticsChange(false)}
                variant="secondary"
              >
                {!analyticsEnabled ? (
                  <Check size={14} aria-hidden />
                ) : (
                  <ShieldOff size={14} aria-hidden />
                )}
                Analytics off
              </Button>
            </div>
          </div>
        </div>
      </section>

      <section
        aria-labelledby="crash-preference-heading"
        className="rounded-lg border border-border bg-card p-5 shadow-low"
      >
        <div className="flex items-start gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
            <ShieldCheck size={19} strokeWidth={1.75} aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h3
              className="text-sm font-semibold text-foreground"
              id="crash-preference-heading"
            >
              Sanitized crash reports
            </h3>
            <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
              Share stable error, component, and severity codes with the app
              version and coarse platform. Reports never include exception
              text, stack variables, breadcrumbs, requests, URLs, paths,
              diagnostics, prompts, evidence, payloads, or tool data. The user
              is limited to Gate account ID and email.
            </p>
            <ul className="mt-3 grid gap-2 text-xs text-muted-foreground sm:grid-cols-2">
              <li>Separate opt-out from product analytics</li>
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
                aria-pressed={crashEnabled}
                disabled={busy}
                onClick={() => onCrashChange(true)}
                variant="secondary"
              >
                {crashEnabled ? (
                  <Check size={14} aria-hidden />
                ) : null}
                Share sanitized crashes
              </Button>
              <Button
                aria-pressed={!crashEnabled}
                disabled={busy}
                onClick={() => onCrashChange(false)}
                variant="secondary"
              >
                {!crashEnabled ? (
                  <Check size={14} aria-hidden />
                ) : (
                  <ShieldOff size={14} aria-hidden />
                )}
                Don&apos;t share crashes
              </Button>
              {crashEnabled ? (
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
      setError("Privacy settings could not be loaded. No preference was changed.");
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const updateAnalytics = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const next = await invoke<AppSettings>("set_product_analytics_enabled", {
        enabled,
      });
      setSettings(next);
      setStatus(
        enabled
          ? "Product analytics is on."
          : "Product analytics is off and pending analytics were deleted.",
      );
      window.dispatchEvent(new CustomEvent("debrix:privacy-changed"));
    } catch {
      setError("The preference was not saved. Analytics remains unchanged.");
    } finally {
      setBusy(false);
    }
  };

  const updateCrash = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const next = await invoke<AppSettings>("set_crash_reporting_enabled", {
        enabled,
      });
      setSettings(next);
      setStatus(
        enabled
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
          "The sanitized test report was accepted. It contained no local evidence or Failure identity.",
        );
      } else if (result === "NOT_CONSENTED") {
        setError("Turn on crash reporting before sending a test report.");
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
            captured agent data. Product analytics and sanitized crash reports
            are enabled by default and can be disabled independently here.
          </p>
        </div>

        {settings ? (
          <PrivacyChoices
            busy={busy}
            analyticsEnabled={settings.productAnalyticsEnabled}
            crashEnabled={settings.crashReportingEnabled}
            crashTestBusy={crashTestBusy}
            error={error}
            onAnalyticsChange={(enabled) => void updateAnalytics(enabled)}
            onCrashChange={(enabled) => void updateCrash(enabled)}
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
