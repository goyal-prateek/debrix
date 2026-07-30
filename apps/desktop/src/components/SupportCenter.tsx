import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useState } from "react";
import type { PortsStatus } from "../lib/ports";
import type { HealthSnapshot } from "../lib/types";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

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
  sessionExpiresAt?: string | null;
  gateRequestId?: string | null;
  gateErrorRequestId?: string | null;
  authErrorRequestId?: string | null;
}

interface BackupInspection {
  status: "VERIFIED";
  ageSeconds: number;
  bytes: number;
}

interface RecoveryExport {
  report: DesktopDiagnostics;
  receipt: { id: string };
}

function downloadReport(result: RecoveryExport) {
  const blob = new Blob([JSON.stringify(result.report, null, 2)], {
    type: "application/json",
  });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `debrix-support-${result.receipt.id}.json`;
  anchor.click();
  URL.revokeObjectURL(url);
}

function Metric({
  label,
  value,
}: {
  label: string;
  value: string | number | null | undefined;
}) {
  return (
    <div className="rounded border border-border bg-background p-3">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="mt-1 break-all font-mono text-sm text-foreground">
        {value ?? "Unavailable"}
      </dd>
    </div>
  );
}

export function SupportCenter() {
  const [diagnostics, setDiagnostics] =
    useState<DesktopDiagnostics | null>(null);
  const [ports, setPorts] = useState<PortsStatus | null>(null);
  const [health, setHealth] = useState<HealthSnapshot | null>(null);
  const [backup, setBackup] = useState<BackupInspection | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const refresh = useCallback(async () => {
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
        "SUPPORT_DIAGNOSTICS_UNAVAILABLE: Local diagnostics could not be read. Evidence remains unchanged.",
      );
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const verifyBackup = async () => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const next = await invoke<BackupInspection>(
        "inspect_latest_recovery_backup",
      );
      setBackup(next);
      setStatus(
        "The latest recovery backup passed bounded integrity and foreign-key checks.",
      );
    } catch (caught) {
      const code =
        typeof caught === "string" && caught.startsWith("RECOVERY_")
          ? caught
          : "RECOVERY_BACKUP_INSPECTION_FAILED";
      setError(`${code}: The backup was not changed.`);
    } finally {
      setBusy(false);
    }
  };

  const exportReport = async () => {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      downloadReport(
        await invoke<RecoveryExport>("export_desktop_recovery_diagnostics"),
      );
      setStatus(
        "Sanitized support diagnostics were exported with an audited receipt.",
      );
    } catch {
      setError(
        "SUPPORT_EXPORT_FAILED: No unaudited report was exposed to the webview.",
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="h-full overflow-y-auto px-5 py-5">
      <div className="mx-auto max-w-5xl space-y-5">
        <section className="rounded-lg border border-border bg-card p-5 shadow-low">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <h2 className="text-lg font-semibold text-foreground">
                Diagnostics & recovery center
              </h2>
              <p className="mt-1 max-w-2xl text-sm leading-6 text-muted-foreground">
                Version, signing, policy, port, backup, and storage metadata
                only. This surface never includes prompts, evidence, payloads,
                paths, email, account or installation IDs, tokens, or artifact
                URLs.
              </p>
            </div>
            <Button disabled={busy} onClick={() => void refresh()}>
              {busy ? "Refreshing…" : "Refresh diagnostics"}
            </Button>
          </div>
        </section>

        {error ? <StatusBanner tone="failure">{error}</StatusBanner> : null}
        {status ? (
          <StatusBanner aria-live="polite" tone="success">
            {status}
          </StatusBanner>
        ) : null}

        {diagnostics && ports && health ? (
          <>
            <section
              aria-labelledby="support-runtime-heading"
              className="rounded-lg border border-border bg-card p-5 shadow-low"
            >
              <h3
                className="text-sm font-semibold text-foreground"
                id="support-runtime-heading"
              >
                Runtime and release
              </h3>
              <dl className="mt-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <Metric label="App version" value={diagnostics.appVersion} />
                <Metric label="macOS" value={diagnostics.osVersion} />
                <Metric label="Signing mode" value={diagnostics.signingMode} />
                <Metric
                  label="Updater-key SHA-256"
                  value={diagnostics.updaterKeyFingerprint}
                />
                <Metric
                  label="Support code"
                  value={diagnostics.supportCode}
                />
                <Metric
                  label="Update policy"
                  value={diagnostics.updatePolicy ?? "NONE"}
                />
              </dl>
            </section>

            <section
              aria-labelledby="support-services-heading"
              className="rounded-lg border border-border bg-card p-5 shadow-low"
            >
              <h3
                className="text-sm font-semibold text-foreground"
                id="support-services-heading"
              >
                Local services and storage
              </h3>
              <dl className="mt-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <Metric
                  label="Evidence storage"
                  value={diagnostics.storageStatus}
                />
                <Metric
                  label="Recovery backup"
                  value={
                    backup?.status ??
                    (diagnostics.backupAvailable ? "AVAILABLE" : "UNAVAILABLE")
                  }
                />
                <Metric
                  label="Backup age"
                  value={
                    backup?.ageSeconds ?? diagnostics.backupAgeSeconds ?? null
                  }
                />
                <Metric
                  label="OTLP listener"
                  value={
                    ports.otlp.listening
                      ? `LISTENING :${ports.otlp.port}`
                      : "NEEDS_ATTENTION"
                  }
                />
                <Metric
                  label="MCP listener"
                  value={
                    ports.mcp.listening
                      ? `LISTENING :${ports.mcp.port}`
                      : "NEEDS_ATTENTION"
                  }
                />
                <Metric
                  label="Database bytes"
                  value={health.dbBytes}
                />
                <Metric
                  label="Payload-object bytes"
                  value={health.payloadsBytes}
                />
                <Metric label="Gate" value={diagnostics.gateStatus} />
                <Metric
                  label="Authentication"
                  value={diagnostics.authStatus}
                />
              </dl>
            </section>

            <section
              aria-labelledby="support-actions-heading"
              className="rounded-lg border border-border bg-card p-5 shadow-low"
            >
              <h3
                className="text-sm font-semibold text-foreground"
                id="support-actions-heading"
              >
                Safe actions
              </h3>
              <div className="mt-4 flex flex-wrap gap-2">
                <Button
                  disabled={busy || !diagnostics.backupAvailable}
                  onClick={() => void verifyBackup()}
                  variant="secondary"
                >
                  Verify recovery backup
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => void exportReport()}
                  variant="secondary"
                >
                  Export audited diagnostics
                </Button>
                <Button
                  disabled={busy}
                  onClick={() => void invoke("reveal_desktop_data_folder")}
                  variant="secondary"
                >
                  Reveal local data folder
                </Button>
                <Button
                  onClick={() => void openUrl("https://debrix.io/privacy")}
                  variant="ghost"
                >
                  Privacy notice
                </Button>
                <Button
                  onClick={() =>
                    void openUrl(
                      `mailto:gprateek015@gmail.com?subject=${encodeURIComponent(
                        `Debrix support · ${diagnostics.supportCode}`,
                      )}`,
                    )
                  }
                  variant="ghost"
                >
                  Email support
                </Button>
              </div>
              <p className="mt-4 text-xs leading-5 text-muted-foreground">
                Send only the stable support code and audited diagnostics
                export. Do not attach a database, payload object, prompt,
                screenshot of evidence, local path, or token.
              </p>
            </section>

            <section
              aria-labelledby="support-requests-heading"
              className="rounded-lg border border-border bg-card p-5 shadow-low"
            >
              <h3
                className="text-sm font-semibold text-foreground"
                id="support-requests-heading"
              >
                Recent safe request IDs
              </h3>
              <dl className="mt-4 grid gap-3 sm:grid-cols-3">
                <Metric
                  label="Policy response"
                  value={diagnostics.gateRequestId}
                />
                <Metric
                  label="Policy error"
                  value={diagnostics.gateErrorRequestId}
                />
                <Metric
                  label="Auth error"
                  value={diagnostics.authErrorRequestId}
                />
              </dl>
            </section>
          </>
        ) : null}
      </div>
    </div>
  );
}
