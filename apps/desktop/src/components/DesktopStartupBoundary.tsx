import { invoke } from "@tauri-apps/api/core";
import { type ReactNode, useEffect, useState } from "react";

type StartupRecoveryStatus =
  | "HEALTHY"
  | "DEGRADED"
  | "RECOVERY_REQUIRED"
  | "RESTART_REQUIRED";

export interface StartupRecoverySnapshot {
  status: StartupRecoveryStatus;
  code?: string | null;
  message: string;
  backupAvailable: boolean;
  backupAgeSeconds?: number | null;
  backupBytes?: number | null;
  sourcePreserved: boolean;
}

interface StartupRecoveryDiagnostics {
  appVersion: string;
  osVersion: string;
  storageStatus: StartupRecoveryStatus;
  storageCode?: string | null;
  backupAvailable: boolean;
  backupAgeSeconds?: number | null;
}

interface RecoveryBackupInspection {
  status: "VERIFIED";
  ageSeconds: number;
  bytes: number;
}

interface DesktopStartupBoundaryProps {
  children: ReactNode;
}

export function DesktopStartupRecovery({
  initial,
}: {
  initial: StartupRecoverySnapshot;
}) {
  const [snapshot, setSnapshot] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [diagnostics, setDiagnostics] =
    useState<StartupRecoveryDiagnostics | null>(null);
  const [backupInspection, setBackupInspection] =
    useState<RecoveryBackupInspection | null>(null);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch {
      setError(
        "The recovery action did not complete. Your existing local data remains preserved.",
      );
    } finally {
      setBusy(false);
    }
  };

  const restore = () =>
    run(async () => {
      setSnapshot(
        await invoke<StartupRecoverySnapshot>(
          "restore_latest_recovery_backup",
        ),
      );
    });
  const restart = () =>
    run(async () => {
      await invoke("restart_desktop_after_recovery");
    });
  const reveal = () =>
    run(async () => {
      await invoke("reveal_desktop_data_folder");
    });
  const inspect = () =>
    run(async () => {
      setDiagnostics(
        await invoke<StartupRecoveryDiagnostics>(
          "get_desktop_recovery_diagnostics",
        ),
      );
    });
  const inspectBackup = () =>
    run(async () => {
      setBackupInspection(
        await invoke<RecoveryBackupInspection>(
          "inspect_latest_recovery_backup",
        ),
      );
    });
  const exportDiagnostics = () =>
    run(async () => {
      const result = await invoke<{
        report: StartupRecoveryDiagnostics;
        receipt: { id: string };
      }>("export_desktop_recovery_diagnostics");
      const blob = new Blob([JSON.stringify(result.report, null, 2)], {
        type: "application/json",
      });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = `debrix-recovery-${result.receipt.id}.json`;
      anchor.click();
      URL.revokeObjectURL(url);
    });

  const restartRequired = snapshot.status === "RESTART_REQUIRED";

  return (
    <main className="flex h-full items-center justify-center overflow-y-auto bg-background px-6 py-8">
      <section
        aria-labelledby="startup-recovery-title"
        className="w-full max-w-2xl rounded-lg border border-warning/40 bg-panel p-7 shadow-sm"
      >
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.18em] text-warning">
          Recovery-only mode
        </p>
        <h1
          className="text-xl font-semibold text-foreground"
          id="startup-recovery-title"
        >
          {restartRequired
            ? "Restart to reopen local evidence"
            : "Local evidence needs recovery"}
        </h1>
        <p className="mt-2 text-sm leading-6 text-muted-foreground">
          {snapshot.message} Debrix has not opened an empty workspace, started
          ingestion, or swept any payload objects.
        </p>
        <dl className="mt-4 grid gap-2 rounded border border-border bg-background p-3 text-xs sm:grid-cols-2">
          <div>
            <dt className="text-muted-foreground">Stable code</dt>
            <dd className="font-mono text-foreground">
              {snapshot.code ?? "RECOVERY_REQUIRED"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Failed source</dt>
            <dd className="text-foreground">
              {snapshot.sourcePreserved ? "Preserved" : "Unavailable"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Verified backup</dt>
            <dd className="text-foreground">
              {snapshot.backupAvailable ? "Available" : "Not available"}
            </dd>
          </div>
          <div>
            <dt className="text-muted-foreground">Normal product UI</dt>
            <dd className="text-foreground">Blocked until a healthy restart</dd>
          </div>
        </dl>
        {error ? (
          <div
            aria-live="polite"
            className="mt-4 rounded border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-foreground"
            role="alert"
          >
            {error}
          </div>
        ) : null}
        <div className="mt-6 grid gap-2 sm:grid-cols-2">
          {restartRequired ? (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restart()}
              type="button"
            >
              Restart Debrix
            </button>
          ) : snapshot.backupAvailable ? (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restore()}
              type="button"
            >
              Restore verified backup
            </button>
          ) : (
            <button
              autoFocus
              className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
              disabled={busy}
              onClick={() => void restart()}
              type="button"
            >
              Restart and retry
            </button>
          )}
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void reveal()}
            type="button"
          >
            Open local data folder
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void inspect()}
            type="button"
          >
            View sanitized diagnostics
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy || !snapshot.backupAvailable}
            onClick={() => void inspectBackup()}
            type="button"
          >
            Verify recovery backup
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void exportDiagnostics()}
            type="button"
          >
            Export recovery report
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground disabled:opacity-50"
            disabled={busy}
            onClick={() => void restart()}
            type="button"
          >
            Restart and retry source
          </button>
        </div>
        {backupInspection ? (
          <p
            className="mt-4 rounded border border-verify/40 bg-success-bg px-3 py-2 text-sm text-success-fg"
            role="status"
          >
            Recovery backup verified · {backupInspection.bytes} bytes ·{" "}
            {backupInspection.ageSeconds}s old
          </p>
        ) : null}
        {diagnostics ? (
          <pre className="mt-4 max-h-64 overflow-auto rounded bg-background p-3 text-xs text-foreground">
            {JSON.stringify(diagnostics, null, 2)}
          </pre>
        ) : null}
        <p className="mt-5 text-xs leading-5 text-muted-foreground">
          Restoring first verifies the backup, then moves the failed database
          and sidecar files into quarantine. It never overwrites the failed
          source in place.
        </p>
      </section>
    </main>
  );
}

function StorageHealthShell({
  storage,
  children,
}: {
  storage: StartupRecoverySnapshot;
  children: ReactNode;
}) {
  if (storage.status !== "DEGRADED") return children;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <aside
        className="border-b border-warning/40 bg-warning/10 px-4 py-2 text-xs text-foreground"
        role="status"
      >
        <strong>Recovery backup needs attention.</strong> {storage.message}{" "}
        <span className="font-mono">{storage.code}</span>
      </aside>
      <div className="min-h-0 flex-1">{children}</div>
    </div>
  );
}

export function DesktopStartupBoundary({
  children,
}: DesktopStartupBoundaryProps) {
  const [storage, setStorage] = useState<StartupRecoverySnapshot | null>(null);

  useEffect(() => {
    void invoke<StartupRecoverySnapshot>("get_startup_recovery_snapshot")
      .then(setStorage)
      .catch(() =>
        setStorage({
          status: "RECOVERY_REQUIRED",
          code: "RECOVERY_STATUS_UNAVAILABLE",
          message: "Debrix could not verify local evidence startup state.",
          backupAvailable: false,
          sourcePreserved: true,
        }),
      );
  }, []);

  if (!storage) {
    return (
      <main
        aria-busy="true"
        className="flex h-full items-center justify-center bg-background text-sm text-muted-foreground"
      >
        Checking local evidence…
      </main>
    );
  }

  if (
    storage.status === "RECOVERY_REQUIRED" ||
    storage.status === "RESTART_REQUIRED"
  ) {
    return <DesktopStartupRecovery initial={storage} />;
  }

  return <StorageHealthShell storage={storage}>{children}</StorageHealthShell>;
}
