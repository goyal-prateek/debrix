import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Clipboard, ShieldCheck } from "lucide-react";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  claudeMcpAddCommand,
  codexMcpAddCommand,
} from "../lib/mcpInstall";
import {
  mcpConfigJson,
  otlpConfigureSnippet,
  type PortsStatus,
} from "../lib/ports";
import type {
  AppSettings,
  ConsentState,
  HealthSnapshot,
  OnboardingStep,
} from "../lib/types";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

export const CURRENT_ONBOARDING_VERSION = 1;

const ORDER: OnboardingStep[] = [
  "PRIVACY",
  "CONSENT",
  "PYTHON_SDK",
  "MCP",
  "DIAGNOSTICS",
  "READY",
];

const LABELS: Record<OnboardingStep, string> = {
  PRIVACY: "Local data",
  CONSENT: "Consent",
  PYTHON_SDK: "Python SDK",
  MCP: "IDE connection",
  DIAGNOSTICS: "Diagnostics",
  READY: "Ready",
};

interface DesktopDiagnostics {
  appVersion: string;
  osVersion: string;
  signingMode: "ADHOC" | "DEVELOPER_ID";
  updaterKeyFingerprint: string;
  supportCode: string;
  storageStatus: string;
  storageCode?: string | null;
  backupAvailable: boolean;
  backupAgeSeconds?: number | null;
  backupBytes?: number | null;
  gateStatus: string;
  authStatus: string;
  updatePolicy?: string | null;
  policyAgeSeconds?: number | null;
}

async function copyText(value: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    return false;
  }
}

function Progress({ step }: { step: OnboardingStep }) {
  const activeIndex = ORDER.indexOf(step);
  return (
    <ol
      aria-label="Onboarding progress"
      className="grid grid-cols-3 gap-2 text-xs sm:grid-cols-6"
    >
      {ORDER.map((item, index) => (
        <li
          aria-current={item === step ? "step" : undefined}
          className={
            index <= activeIndex
              ? "rounded border border-ring/40 bg-accent/10 px-2 py-2 text-center text-foreground"
              : "rounded border border-border px-2 py-2 text-center text-muted-foreground"
          }
          key={item}
        >
          <span className="block font-mono text-[10px]">
            {index < activeIndex ? "✓" : index + 1}
          </span>
          {LABELS[item]}
        </li>
      ))}
    </ol>
  );
}

function Choice({
  label,
  value,
  onChange,
  busy,
}: {
  label: string;
  value: ConsentState;
  onChange: (value: "GRANTED" | "DENIED") => void;
  busy: boolean;
}) {
  return (
    <section className="rounded border border-border bg-background p-4">
      <h2 className="text-sm font-semibold text-foreground">{label}</h2>
      <div className="mt-3 flex flex-wrap gap-2" role="group" aria-label={label}>
        <Button
          aria-pressed={value === "GRANTED"}
          disabled={busy}
          onClick={() => onChange("GRANTED")}
          variant="secondary"
        >
          {value === "GRANTED" ? <Check size={14} aria-hidden /> : null}
          Allow
        </Button>
        <Button
          aria-pressed={value === "DENIED"}
          disabled={busy}
          onClick={() => onChange("DENIED")}
          variant="secondary"
        >
          {value === "DENIED" ? <Check size={14} aria-hidden /> : null}
          Keep off
        </Button>
      </div>
    </section>
  );
}

export function DesktopOnboarding({
  children,
}: {
  children: ReactNode;
}) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [ports, setPorts] = useState<PortsStatus | null>(null);
  const [diagnostics, setDiagnostics] =
    useState<DesktopDiagnostics | null>(null);
  const [health, setHealth] = useState<HealthSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);

  const refresh = useCallback(async () => {
    setError(null);
    try {
      const [nextSettings, nextPorts] = await Promise.all([
        invoke<AppSettings>("get_app_settings"),
        invoke<PortsStatus>("ports_status"),
      ]);
      setSettings(nextSettings);
      setPorts(nextPorts);
    } catch {
      setError(
        "Onboarding state could not be loaded safely. Retry without deleting local data.",
      );
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const step = settings?.onboardingStep ?? "PRIVACY";
  useEffect(() => {
    if (!settings) return;
    headingRef.current?.focus();
  }, [settings, step]);

  const advance = async (nextStep: OnboardingStep) => {
    setBusy(true);
    setError(null);
    try {
      setSettings(
        await invoke<AppSettings>("advance_desktop_onboarding", {
          nextStep,
        }),
      );
    } catch (caught) {
      const code =
        typeof caught === "string" && caught.startsWith("ONBOARDING_")
          ? caught
          : "ONBOARDING_PROGRESS_FAILED";
      setError(
        `${code}: This step was not saved. Your prior progress remains available.`,
      );
    } finally {
      setBusy(false);
    }
  };

  const updateConsent = async (
    command:
      | "set_product_analytics_consent"
      | "set_crash_reporting_consent",
    consent: "GRANTED" | "DENIED",
  ) => {
    setBusy(true);
    setError(null);
    try {
      setSettings(await invoke<AppSettings>(command, { consent }));
    } catch {
      setError(
        "The consent choice was not saved. Nothing new was enabled; retry this step.",
      );
    } finally {
      setBusy(false);
    }
  };

  const inspectDiagnostics = async () => {
    setBusy(true);
    setError(null);
    try {
      const [nextDiagnostics, nextPorts, nextHealth] = await Promise.all([
        invoke<DesktopDiagnostics>("get_desktop_recovery_diagnostics"),
        invoke<PortsStatus>("ports_status"),
        invoke<HealthSnapshot>("ingest_health"),
      ]);
      setDiagnostics(nextDiagnostics);
      setPorts(nextPorts);
      setHealth(nextHealth);
    } catch {
      setError(
        "System diagnostics could not be read. No local evidence was changed.",
      );
    } finally {
      setBusy(false);
    }
  };

  const complete = async () => {
    setBusy(true);
    setError(null);
    try {
      setSettings(await invoke<AppSettings>("complete_desktop_onboarding"));
    } catch {
      setError(
        "ONBOARDING_NOT_READY: Completion was not saved. Review the remaining step.",
      );
    } finally {
      setBusy(false);
    }
  };

  const copy = async (key: string, value: string) => {
    if (!(await copyText(value))) {
      setError("Clipboard access was unavailable. Select and copy the text manually.");
      return;
    }
    setCopied(key);
    window.setTimeout(() => setCopied(null), 1800);
  };

  if (
    settings &&
    (settings.onboardingCompletedVersion ?? 0) >= CURRENT_ONBOARDING_VERSION
  ) {
    return children;
  }

  if (!settings) {
    return (
      <main className="flex h-full items-center justify-center bg-background px-6">
        <section className="w-full max-w-lg rounded-lg border border-border bg-panel p-7">
          <h1 className="text-lg font-semibold text-foreground">
            {error ? "Onboarding needs attention" : "Loading onboarding…"}
          </h1>
          {error ? (
            <>
              <StatusBanner className="mt-4" tone="failure">
                {error}
              </StatusBanner>
              <Button className="mt-4" onClick={() => void refresh()}>
                Retry
              </Button>
            </>
          ) : (
            <p aria-live="polite" className="mt-2 text-sm text-muted-foreground">
              Reading versioned local progress.
            </p>
          )}
        </section>
      </main>
    );
  }

  const consentComplete =
    (settings.productAnalyticsConsent ?? "UNSET") !== "UNSET" &&
    (settings.crashReportingConsent ?? "UNSET") !== "UNSET";
  const otlpUrl = ports?.otlp.url ?? "http://127.0.0.1:17418";
  const mcpUrl = ports?.mcp.url ?? "http://127.0.0.1:17419/mcp";

  return (
    <main className="h-full overflow-y-auto bg-background px-6 py-8">
      <section
        aria-labelledby="desktop-onboarding-title"
        className="mx-auto w-full max-w-4xl rounded-xl border border-border bg-panel p-7 shadow-high"
      >
        <p className="text-xs font-semibold uppercase tracking-[0.18em] text-muted-foreground">
          Private Gate onboarding · v{CURRENT_ONBOARDING_VERSION}
        </p>
        <h1
          className="mt-2 rounded text-2xl font-semibold text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring"
          id="desktop-onboarding-title"
          ref={headingRef}
          tabIndex={-1}
        >
          {LABELS[step]}
        </h1>
        <div className="mt-5">
          <Progress step={step} />
        </div>

        <div className="mt-7">
          {step === "PRIVACY" ? (
            <div className="space-y-5">
              <div className="flex items-start gap-4">
                <span className="rounded-lg bg-muted p-3 text-foreground">
                  <ShieldCheck aria-hidden size={24} />
                </span>
                <div>
                  <h2 className="text-lg font-semibold text-foreground">
                    Your traces and evidence stay on this Mac
                  </h2>
                  <p className="mt-2 max-w-2xl text-sm leading-6 text-muted-foreground">
                    Debrix stores prompts, payloads, experiments, audit history,
                    and Fixed proof locally. Gate checks compatibility and
                    access, but it cannot silently modify or upload forensic
                    evidence.
                  </p>
                </div>
              </div>
              <ul className="grid gap-3 text-sm text-muted-foreground sm:grid-cols-2">
                <li className="rounded border border-border p-3">
                  Supabase and S3 are never contacted directly by the webview.
                </li>
                <li className="rounded border border-border p-3">
                  Diagnostics exclude evidence, paths, tokens, email, and IDs.
                </li>
                <li className="rounded border border-border p-3">
                  Analytics and crash reports remain off until you choose.
                </li>
                <li className="rounded border border-border p-3">
                  Recovery preserves failed source data before any restore.
                </li>
              </ul>
              <div className="flex flex-wrap gap-2">
                <Button
                  disabled={busy}
                  onClick={() => void advance("CONSENT")}
                >
                  Continue
                </Button>
                <Button
                  onClick={() => void openUrl("https://debrix.io/privacy")}
                  variant="ghost"
                >
                  Read privacy notice
                </Button>
              </div>
            </div>
          ) : null}

          {step === "CONSENT" ? (
            <div className="space-y-4">
              <p className="text-sm leading-6 text-muted-foreground">
                Choose separately. Both are optional, default off, and
                reversible from Privacy settings.
              </p>
              <div className="grid gap-4 sm:grid-cols-2">
                <Choice
                  busy={busy}
                  label="Anonymous product analytics"
                  onChange={(value) =>
                    void updateConsent("set_product_analytics_consent", value)
                  }
                  value={settings.productAnalyticsConsent ?? "UNSET"}
                />
                <Choice
                  busy={busy}
                  label="Sanitized crash reports"
                  onChange={(value) =>
                    void updateConsent("set_crash_reporting_consent", value)
                  }
                  value={settings.crashReportingConsent ?? "UNSET"}
                />
              </div>
              <p className="text-xs leading-5 text-muted-foreground">
                Neither channel can contain prompts, payloads, trace or Failure
                IDs, URLs, file paths, email, account state, stack variables, or
                session replay.
              </p>
              <Button
                disabled={busy || !consentComplete}
                onClick={() => void advance("PYTHON_SDK")}
              >
                Save choices and continue
              </Button>
            </div>
          ) : null}

          {step === "PYTHON_SDK" ? (
            <div className="space-y-5">
              <p className="text-sm leading-6 text-muted-foreground">
                Instrument a Python agent and send OTLP/HTTP to Debrix on this
                Mac. No cloud collector is involved.
              </p>
              <div className="space-y-3 rounded border border-border bg-background p-4 font-mono text-sm">
                <p>pip install debrix</p>
                <p>from debrix import configure</p>
                <p>{otlpConfigureSnippet(otlpUrl)}</p>
              </div>
              <p className="text-xs text-muted-foreground">
                OTLP listener: {ports?.otlp.listening ? "Listening" : "Not listening"} ·{" "}
                {otlpUrl}
              </p>
              <div className="flex flex-wrap gap-2">
                <Button
                  onClick={() =>
                    void copy(
                      "python",
                      `pip install debrix\nfrom debrix import configure\n${otlpConfigureSnippet(otlpUrl)}`,
                    )
                  }
                  variant="secondary"
                >
                  <Clipboard size={14} aria-hidden />
                  {copied === "python" ? "Copied" : "Copy setup"}
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => void advance("MCP")}
                >
                  I connected the SDK
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => void advance("MCP")}
                  variant="ghost"
                >
                  I’ll connect it later
                </Button>
              </div>
            </div>
          ) : null}

          {step === "MCP" ? (
            <div className="space-y-5">
              <p className="text-sm leading-6 text-muted-foreground">
                Connect your coding agent to the local read/control surface.
                MCP is separate from OTLP ingestion.
              </p>
              <div className="rounded border border-border bg-background p-4">
                <p className="font-mono text-sm">{mcpUrl}</p>
                <p className="mt-2 text-xs text-muted-foreground">
                  MCP listener: {ports?.mcp.listening ? "Listening" : "Not listening"}
                </p>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  onClick={() =>
                    void copy("codex", codexMcpAddCommand(mcpUrl))
                  }
                  variant="secondary"
                >
                  Copy Codex command
                </Button>
                <Button
                  onClick={() =>
                    void copy("claude", claudeMcpAddCommand(mcpUrl))
                  }
                  variant="secondary"
                >
                  Copy Claude command
                </Button>
                <Button
                  onClick={() =>
                    void copy("cursor", mcpConfigJson(mcpUrl, "cursor"))
                  }
                  variant="secondary"
                >
                  Copy Cursor JSON
                </Button>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button
                  disabled={busy}
                  onClick={() => void advance("DIAGNOSTICS")}
                >
                  I connected my IDE
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => void advance("DIAGNOSTICS")}
                  variant="ghost"
                >
                  I’ll connect it later
                </Button>
              </div>
            </div>
          ) : null}

          {step === "DIAGNOSTICS" ? (
            <div className="space-y-5">
              <p className="text-sm leading-6 text-muted-foreground">
                Run a bounded local readiness check. It returns service state,
                versions, byte totals, and stable codes—never evidence bodies or
                identity.
              </p>
              <Button disabled={busy} onClick={() => void inspectDiagnostics()}>
                {busy ? "Checking…" : "Run system diagnostics"}
              </Button>
              {diagnostics && health && ports ? (
                <dl className="grid gap-3 text-sm sm:grid-cols-2">
                  {[
                    ["Storage", diagnostics.storageStatus],
                    ["Gate", diagnostics.gateStatus],
                    ["Authentication", diagnostics.authStatus],
                    [
                      "OTLP",
                      ports.otlp.listening ? "LISTENING" : "NEEDS_ATTENTION",
                    ],
                    [
                      "MCP",
                      ports.mcp.listening ? "LISTENING" : "NEEDS_ATTENTION",
                    ],
                    [
                      "Local storage",
                      `${health.dbBytes + health.payloadsBytes} bytes`,
                    ],
                  ].map(([label, value]) => (
                    <div
                      className="rounded border border-border bg-background p-3"
                      key={label}
                    >
                      <dt className="text-xs text-muted-foreground">{label}</dt>
                      <dd className="mt-1 font-mono text-foreground">{value}</dd>
                    </div>
                  ))}
                </dl>
              ) : null}
              <Button
                disabled={busy || !diagnostics}
                onClick={() => void advance("READY")}
              >
                Continue after review
              </Button>
            </div>
          ) : null}

          {step === "READY" ? (
            <div className="space-y-5">
              <StatusBanner tone="success">
                Debrix is ready. You can change privacy, connections, and
                diagnostics later from Settings.
              </StatusBanner>
              <p className="text-sm leading-6 text-muted-foreground">
                Start an instrumented Python run, open Traces, promote a failed
                trace to a Failure, and use an experiment for diagnosis. Only a
                no-override verification can produce Fixed proof.
              </p>
              <Button disabled={busy} onClick={() => void complete()}>
                Open Debrix
              </Button>
            </div>
          ) : null}
        </div>

        {error ? (
          <StatusBanner className="mt-5" tone="failure">
            {error}
          </StatusBanner>
        ) : null}
        <p className="mt-6 text-xs text-muted-foreground">
          Progress is stored atomically on this Mac and resumes after restart.
          Support: gprateek015@gmail.com
        </p>
      </section>
    </main>
  );
}
