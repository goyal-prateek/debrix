import { invoke } from "@tauri-apps/api/core";
import { Bug, ShieldCheck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { captureProductEvent } from "../lib/productAnalytics";
import type { AppSettings } from "../lib/types";
import { Button } from "./ui/Button";

let appOpenedCaptured = false;

function captureAppOpenedOnce(): void {
  if (appOpenedCaptured) return;
  appOpenedCaptured = true;
  void captureProductEvent({
    event: "APP_OPENED",
    route: "FAILURES",
  }).catch(() => undefined);
}

export function AnalyticsConsentChoice({
  busy = false,
  error,
  onChoose,
  onReview,
}: {
  busy?: boolean;
  error?: string | null;
  onChoose: (consent: "GRANTED" | "DENIED") => void;
  onReview: () => void;
}) {
  return (
    <aside
      aria-labelledby="analytics-consent-title"
      className="border-b border-border bg-panel px-5 py-3"
    >
      <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-3">
        <ShieldCheck
          className="shrink-0 text-foreground"
          size={18}
          strokeWidth={1.75}
          aria-hidden
        />
        <div className="min-w-0 flex-1">
          <h2
            className="text-sm font-semibold text-foreground"
            id="analytics-consent-title"
          >
            Help improve Debrix with anonymous usage milestones?
          </h2>
          <p className="text-xs leading-relaxed text-muted-foreground">
            No prompts, evidence, payloads, tool activity, IDs, email, screen
            capture, or session replay. Debrix works fully if you decline.
          </p>
        </div>
        <Button
          disabled={busy}
          onClick={() => onChoose("GRANTED")}
          size="sm"
          variant="secondary"
        >
          Share anonymous usage
        </Button>
        <Button
          disabled={busy}
          onClick={() => onChoose("DENIED")}
          size="sm"
          variant="secondary"
        >
          Continue without sharing
        </Button>
        <Button disabled={busy} onClick={onReview} size="sm" variant="ghost">
          Review details
        </Button>
      </div>
      {error ? (
        <p
          className="mx-auto mt-2 max-w-6xl text-xs text-danger-fg"
          role="alert"
        >
          {error}
        </p>
      ) : null}
    </aside>
  );
}

export function AnalyticsConsentPrompt({
  onReview,
}: {
  onReview: () => void;
}) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await invoke<AppSettings>("get_app_settings");
      setSettings(next);
      if (next.productAnalyticsConsent === "GRANTED") {
        captureAppOpenedOnce();
      }
    } catch {
      setSettings(null);
    }
  }, []);

  useEffect(() => {
    void refresh();
    window.addEventListener("debrix:privacy-changed", refresh);
    return () => window.removeEventListener("debrix:privacy-changed", refresh);
  }, [refresh]);

  const choose = async (consent: "GRANTED" | "DENIED") => {
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<AppSettings>(
        "set_product_analytics_consent",
        { consent },
      );
      setSettings(next);
      if (consent === "GRANTED") captureAppOpenedOnce();
      window.dispatchEvent(new CustomEvent("debrix:privacy-changed"));
    } catch {
      setError(
        "The preference was not saved. No analytics was enabled. Try again or review Privacy settings.",
      );
    } finally {
      setBusy(false);
    }
  };

  if (!settings || (settings.productAnalyticsConsent ?? "UNSET") !== "UNSET") {
    return null;
  }

  return (
    <AnalyticsConsentChoice
      busy={busy}
      error={error}
      onChoose={(consent) => void choose(consent)}
      onReview={onReview}
    />
  );
}

export function CrashConsentChoice({
  busy = false,
  error,
  onChoose,
  onReview,
}: {
  busy?: boolean;
  error?: string | null;
  onChoose: (consent: "GRANTED" | "DENIED") => void;
  onReview: () => void;
}) {
  return (
    <aside
      aria-labelledby="crash-consent-title"
      className="border-b border-border bg-panel px-5 py-3"
    >
      <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-3">
        <Bug
          className="shrink-0 text-foreground"
          size={18}
          strokeWidth={1.75}
          aria-hidden
        />
        <div className="min-w-0 flex-1">
          <h2
            className="text-sm font-semibold text-foreground"
            id="crash-consent-title"
          >
            Share sanitized crash codes when Debrix fails?
          </h2>
          <p className="text-xs leading-relaxed text-muted-foreground">
            No exception text, stacks, paths, requests, identity, prompts,
            evidence, payloads, or tool data. Debrix works fully if you decline.
          </p>
        </div>
        <Button
          disabled={busy}
          onClick={() => onChoose("GRANTED")}
          size="sm"
          variant="secondary"
        >
          Share sanitized crashes
        </Button>
        <Button
          disabled={busy}
          onClick={() => onChoose("DENIED")}
          size="sm"
          variant="secondary"
        >
          Continue without crash reports
        </Button>
        <Button disabled={busy} onClick={onReview} size="sm" variant="ghost">
          Review details
        </Button>
      </div>
      {error ? (
        <p
          className="mx-auto mt-2 max-w-6xl text-xs text-danger-fg"
          role="alert"
        >
          {error}
        </p>
      ) : null}
    </aside>
  );
}

export function CrashConsentPrompt({
  onReview,
}: {
  onReview: () => void;
}) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setSettings(await invoke<AppSettings>("get_app_settings"));
    } catch {
      setSettings(null);
    }
  }, []);

  useEffect(() => {
    void refresh();
    window.addEventListener("debrix:privacy-changed", refresh);
    return () => window.removeEventListener("debrix:privacy-changed", refresh);
  }, [refresh]);

  const choose = async (consent: "GRANTED" | "DENIED") => {
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<AppSettings>(
        "set_crash_reporting_consent",
        { consent },
      );
      setSettings(next);
      window.dispatchEvent(new CustomEvent("debrix:privacy-changed"));
    } catch {
      setError(
        "The preference was not saved. No crash reporting was enabled. Try again or review Privacy settings.",
      );
    } finally {
      setBusy(false);
    }
  };

  if (
    !settings ||
    (settings.productAnalyticsConsent ?? "UNSET") === "UNSET" ||
    (settings.crashReportingConsent ?? "UNSET") !== "UNSET"
  ) {
    return null;
  }

  return (
    <CrashConsentChoice
      busy={busy}
      error={error}
      onChoose={(consent) => void choose(consent)}
      onReview={onReview}
    />
  );
}
