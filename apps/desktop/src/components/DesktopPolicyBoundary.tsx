import * as Dialog from "@radix-ui/react-dialog";
import { invoke } from "@tauri-apps/api/core";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  deriveDesktopGateDecision,
  optionalUpdateIsDismissed,
  OPTIONAL_UPDATE_STORAGE_PREFIX,
  type DesktopGateDecision,
  type DesktopGateSnapshot,
  type GatePolicy,
} from "../lib/desktopGateState";
import { captureProductEvent } from "../lib/productAnalytics";
import type { AuditExportReceipt } from "../lib/types";
import type { DesktopAuthSnapshot } from "./DesktopGateBoundary";

interface DesktopPolicyBoundaryProps {
  authSnapshot: DesktopAuthSnapshot;
  children: ReactNode;
  onAuthChanged: (snapshot: DesktopAuthSnapshot) => void;
}

interface DesktopUpdateError {
  code: string;
  message: string;
  retryable: boolean;
}

interface DesktopRecoveryDiagnostics {
  appVersion: string;
  osVersion: string;
  gateStatus: string;
  authStatus: string;
  updatePolicy?: string | null;
  policyAgeSeconds?: number | null;
  sessionExpiresAt?: string | null;
  gateRequestId?: string | null;
  gateErrorRequestId?: string | null;
  authErrorRequestId?: string | null;
}

interface DesktopRecoveryExport {
  report: DesktopRecoveryDiagnostics;
  receipt: AuditExportReceipt;
}

function safeUpdateError(error: unknown): DesktopUpdateError {
  if (
    error &&
    typeof error === "object" &&
    "code" in error &&
    typeof error.code === "string" &&
    "message" in error &&
    typeof error.message === "string"
  ) {
    return {
      code: error.code.slice(0, 64),
      message: error.message.slice(0, 512),
      retryable:
        "retryable" in error && typeof error.retryable === "boolean"
          ? error.retryable
          : false,
    };
  }
  return {
    code: "UPDATE_UNAVAILABLE",
    message: "Debrix could not download and verify the update safely.",
    retryable: true,
  };
}

interface UpdateActions {
  busy: boolean;
  error: DesktopUpdateError | null;
  onDiagnostics: () => void;
  onExport: () => void;
  onLogout: () => void;
  onRetry: () => void;
  onUpdate: () => void;
}

export function OptionalUpdateBanner({
  policy,
  actions,
  onSkip,
  onRemind,
}: {
  policy: GatePolicy;
  actions: UpdateActions;
  onSkip: () => void;
  onRemind: () => void;
}) {
  return (
    <aside
      aria-labelledby="optional-update-title"
      className="border-b border-border bg-panel px-5 py-3"
    >
      <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <h2
            className="text-sm font-semibold text-foreground"
            id="optional-update-title"
          >
            Debrix {policy.latestVersion} is available
          </h2>
          <p className="text-xs text-muted-foreground">
            This update is optional. Your local traces and evidence are not
            changed by checking for or downloading it.
          </p>
        </div>
        <button
          className="rounded bg-fg px-3 py-1.5 text-xs font-semibold text-background disabled:opacity-50"
          disabled={actions.busy}
          onClick={actions.onUpdate}
          type="button"
        >
          {actions.busy ? "Updating…" : "Download"}
        </button>
        <button
          className="rounded border border-border px-3 py-1.5 text-xs text-foreground"
          disabled={actions.busy}
          onClick={onRemind}
          type="button"
        >
          Remind tomorrow
        </button>
        <button
          className="rounded px-3 py-1.5 text-xs text-muted-foreground"
          disabled={actions.busy}
          onClick={onSkip}
          type="button"
        >
          Skip
        </button>
      </div>
      {actions.error ? (
        <p
          aria-live="polite"
          className="mx-auto mt-2 max-w-6xl text-xs text-danger"
          role="alert"
        >
          {actions.error.message}
        </p>
      ) : null}
    </aside>
  );
}

export function DesktopUpdateBlocker({
  policy,
  actions,
  offlineUntil,
}: {
  policy: GatePolicy;
  actions: UpdateActions;
  offlineUntil?: string;
}) {
  return (
    <main className="flex h-full items-center justify-center bg-background px-6">
      <section
        aria-labelledby="required-update-title"
        className="w-full max-w-xl rounded-lg border border-border bg-panel p-7 shadow-sm"
      >
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.18em] text-warning">
          Required safety update
        </p>
        <h1
          className="text-xl font-semibold text-foreground"
          id="required-update-title"
        >
          Update Debrix to continue
        </h1>
        <p className="mt-2 text-sm leading-6 text-muted-foreground">
          Version {policy.latestVersion} is required by the current compatibility
          policy. Normal product views are paused, while update, authentication,
          diagnostics, export, and recovery remain available.
        </p>
        {offlineUntil ? (
          <p className="mt-3 rounded border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-foreground">
            Debrix is using its last validated policy until{" "}
            {new Date(offlineUntil).toLocaleString()}. Reconnect before updating.
          </p>
        ) : null}
        {actions.error ? (
          <div
            aria-live="polite"
            className="mt-4 rounded border border-danger/40 bg-danger/10 px-3 py-2 text-sm text-foreground"
            role="alert"
          >
            {actions.error.message}
          </div>
        ) : null}
        <div className="mt-6 grid gap-2 sm:grid-cols-2">
          <button
            autoFocus
            className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background disabled:opacity-50"
            disabled={actions.busy}
            onClick={actions.onUpdate}
            type="button"
          >
            {actions.busy ? "Downloading and verifying…" : "Update Debrix"}
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onRetry}
            type="button"
          >
            Retry safety check
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onDiagnostics}
            type="button"
          >
            Diagnostics
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onExport}
            type="button"
          >
            Export recovery report
          </button>
          <button
            className="rounded px-4 py-2 text-sm text-muted-foreground sm:col-span-2"
            onClick={actions.onLogout}
            type="button"
          >
            Sign out or change account
          </button>
        </div>
        <p className="mt-5 text-xs leading-5 text-muted-foreground">
          Recovery actions do not rewrite or delete the local SQLite database,
          payload objects, prompts, or evidence.
        </p>
      </section>
    </main>
  );
}

export function DesktopRecoveryPanel({
  decision,
  actions,
}: {
  decision: Extract<
    DesktopGateDecision,
    { kind: "recovery" | "grace-expired" }
  >;
  actions: UpdateActions;
}) {
  return (
    <main className="flex h-full items-center justify-center bg-background px-6">
      <section
        aria-labelledby="desktop-recovery-title"
        className="w-full max-w-xl rounded-lg border border-border bg-panel p-7 shadow-sm"
      >
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.18em] text-warning">
          Recovery mode
        </p>
        <h1
          className="text-xl font-semibold text-foreground"
          id="desktop-recovery-title"
        >
          Debrix needs a fresh safety check
        </h1>
        <p className="mt-2 text-sm leading-6 text-muted-foreground">
          {decision.reason} Normal product views stay closed until a valid policy
          and authorization are available.
        </p>
        <div className="mt-6 grid gap-2 sm:grid-cols-2">
          <button
            autoFocus
            className="rounded bg-fg px-4 py-2 text-sm font-semibold text-background"
            onClick={actions.onRetry}
            type="button"
          >
            Retry connection
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onDiagnostics}
            type="button"
          >
            Diagnostics
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onExport}
            type="button"
          >
            Export recovery report
          </button>
          <button
            className="rounded border border-border px-4 py-2 text-sm text-foreground"
            onClick={actions.onLogout}
            type="button"
          >
            Sign out
          </button>
        </div>
        <p className="mt-5 text-xs leading-5 text-muted-foreground">
          Recovery mode leaves all local evidence untouched.
        </p>
      </section>
    </main>
  );
}

function DiagnosticsDialog({
  diagnostics,
  onClose,
}: {
  diagnostics: DesktopRecoveryDiagnostics;
  onClose: () => void;
}) {
  return (
    <Dialog.Root
      open
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[var(--z-modal)] bg-overlay" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-[calc(var(--z-modal)+1)] w-[min(36rem,calc(100vw-3rem))] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-border bg-panel p-6 shadow-xl outline-none">
          <Dialog.Title
            className="text-lg font-semibold text-foreground"
          >
            Sanitized Gate diagnostics
          </Dialog.Title>
          <Dialog.Description className="mt-1 text-xs text-muted-foreground">
            This report excludes emails, tokens, artifact URLs, local paths,
            prompts, payloads, and evidence.
          </Dialog.Description>
          <pre className="mt-4 max-h-80 overflow-auto rounded bg-background p-3 text-xs text-foreground">
            {JSON.stringify(diagnostics, null, 2)}
          </pre>
          <Dialog.Close asChild>
            <button
              autoFocus
              className="mt-4 rounded bg-fg px-4 py-2 text-sm font-semibold text-background"
              type="button"
            >
              Close
            </button>
          </Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function DesktopPolicyBoundary({
  authSnapshot,
  children,
  onAuthChanged,
}: DesktopPolicyBoundaryProps) {
  const [gateSnapshot, setGateSnapshot] =
    useState<DesktopGateSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [updateError, setUpdateError] = useState<DesktopUpdateError | null>(
    null,
  );
  const [diagnostics, setDiagnostics] =
    useState<DesktopRecoveryDiagnostics | null>(null);
  const [dismissalRevision, setDismissalRevision] = useState(0);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const promptedUpdateKey = useRef<string | null>(null);

  const loadGate = useCallback(async () => {
    try {
      setGateSnapshot(
        await invoke<DesktopGateSnapshot>("get_desktop_gate_snapshot"),
      );
    } catch (caught) {
      setGateSnapshot({
        status: "DEGRADED",
        lastError: safeUpdateError(caught),
      });
    }
  }, []);

  const refreshGate = useCallback(async () => {
    try {
      setGateSnapshot(
        await invoke<DesktopGateSnapshot>("refresh_desktop_gate_policy"),
      );
    } catch {
      await loadGate();
    }
  }, [loadGate]);

  useEffect(() => {
    void loadGate().then(refreshGate);
  }, [loadGate, refreshGate]);

  useEffect(() => {
    const interval = window.setInterval(() => {
      void refreshGate();
    }, 30 * 60 * 1000);
    return () => window.clearInterval(interval);
  }, [refreshGate]);

  useEffect(() => {
    const interval = window.setInterval(() => setNowMs(Date.now()), 30 * 1000);
    return () => window.clearInterval(interval);
  }, []);

  const decision = useMemo(
    () => deriveDesktopGateDecision(authSnapshot, gateSnapshot, nowMs),
    [authSnapshot, gateSnapshot, nowMs],
  );

  useEffect(() => {
    const policy =
      decision.kind === "optional-update" || decision.kind === "required-update"
        ? decision.policy
        : decision.kind === "offline-grace" &&
            decision.productMode !== "normal"
          ? decision.policy
          : null;
    if (!policy) return;
    const key = `${policy.latestVersion}:${policy.updatePolicy}`;
    if (promptedUpdateKey.current === key) return;
    promptedUpdateKey.current = key;
    void captureProductEvent({
      event: "UPDATE_PROMPTED",
      route: "UPDATE",
      outcome: policy.updatePolicy === "REQUIRED" ? "BLOCKED" : undefined,
    }).catch(() => undefined);
  }, [decision]);

  const installUpdate = useCallback(async () => {
    if (busy) return;
    setBusy(true);
    setUpdateError(null);
    try {
      await invoke("install_desktop_update");
      void captureProductEvent({
        event: "UPDATE_INSTALLED",
        route: "UPDATE",
        outcome: "SUCCEEDED",
      }).catch(() => undefined);
    } catch (caught) {
      setUpdateError(safeUpdateError(caught));
      await loadGate();
    } finally {
      setBusy(false);
    }
  }, [busy, loadGate]);

  const logout = useCallback(async () => {
    try {
      onAuthChanged(
        await invoke<DesktopAuthSnapshot>("logout_desktop_session"),
      );
    } catch {
      onAuthChanged({ status: "SIGNED_OUT" });
    }
  }, [onAuthChanged]);

  const loadDiagnostics = useCallback(async () => {
    try {
      const next = await invoke<DesktopRecoveryDiagnostics>(
        "get_desktop_recovery_diagnostics",
      );
      setDiagnostics(next);
      return next;
    } catch {
      setUpdateError({
        code: "DIAGNOSTICS_UNAVAILABLE",
        message: "Sanitized recovery diagnostics are temporarily unavailable.",
        retryable: true,
      });
      return null;
    }
  }, []);

  const exportDiagnostics = useCallback(async () => {
    try {
      const result = await invoke<DesktopRecoveryExport>(
        "export_desktop_recovery_diagnostics",
      );
      setDiagnostics(result.report);
      const blob = new Blob([`${JSON.stringify(result, null, 2)}\n`], {
        type: "application/json",
      });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = `debrix-recovery-${result.receipt.id}.json`;
      anchor.click();
      URL.revokeObjectURL(url);
      void captureProductEvent({
        event: "DIAGNOSTICS_EXPORTED",
        route: "DIAGNOSTICS",
        outcome: "SUCCEEDED",
      }).catch(() => undefined);
    } catch {
      setUpdateError({
        code: "DIAGNOSTICS_EXPORT_UNAVAILABLE",
        message: "Sanitized recovery diagnostics could not be exported safely.",
        retryable: true,
      });
    }
  }, []);

  const retrySafety = useCallback(async () => {
    setUpdateError(null);
    if (authSnapshot.status === "DEGRADED") {
      try {
        onAuthChanged(
          await invoke<DesktopAuthSnapshot>("refresh_desktop_session"),
        );
      } catch {
        // The existing sanitized offline state remains authoritative.
      }
    }
    await refreshGate();
    setNowMs(Date.now());
  }, [authSnapshot.status, onAuthChanged, refreshGate]);

  const actions: UpdateActions = {
    busy,
    error: updateError,
    onDiagnostics: () => void loadDiagnostics(),
    onExport: () => void exportDiagnostics(),
    onLogout: () => void logout(),
    onRetry: () => void retrySafety(),
    onUpdate: () => void installUpdate(),
  };

  if (decision.kind === "loading") {
    return (
      <main
        aria-busy="true"
        className="flex h-full items-center justify-center bg-background text-sm text-muted-foreground"
      >
        Establishing desktop safety policy…
      </main>
    );
  }
  if (decision.kind === "recovery" || decision.kind === "grace-expired") {
    return (
      <>
        <DesktopRecoveryPanel actions={actions} decision={decision} />
        {diagnostics ? (
          <DiagnosticsDialog
            diagnostics={diagnostics}
            onClose={() => setDiagnostics(null)}
          />
        ) : null}
      </>
    );
  }
  if (decision.kind === "required-update") {
    return (
      <>
        <DesktopUpdateBlocker actions={actions} policy={decision.policy} />
        {diagnostics ? (
          <DiagnosticsDialog
            diagnostics={diagnostics}
            onClose={() => setDiagnostics(null)}
          />
        ) : null}
      </>
    );
  }
  if (
    decision.kind === "offline-grace" &&
    decision.productMode === "required-update"
  ) {
    return (
      <>
        <DesktopUpdateBlocker
          actions={actions}
          offlineUntil={decision.expiresAt}
          policy={decision.policy}
        />
        {diagnostics ? (
          <DiagnosticsDialog
            diagnostics={diagnostics}
            onClose={() => setDiagnostics(null)}
          />
        ) : null}
      </>
    );
  }

  const optionalPolicy =
    decision.kind === "optional-update"
      ? decision.policy
      : decision.kind === "offline-grace" &&
          decision.productMode === "optional-update"
        ? decision.policy
        : null;
  const optionalDismissed =
    optionalPolicy !== null &&
    optionalUpdateIsDismissed(
      optionalPolicy.latestVersion,
      window.localStorage,
    );
  const showOptional = optionalPolicy !== null && !optionalDismissed;
  void dismissalRevision;

  return (
    <>
      {decision.kind === "offline-grace" ? (
        <div
          aria-live="polite"
          className="border-b border-warning/40 bg-warning/10 px-5 py-2 text-center text-xs text-foreground"
          role="status"
        >
          Offline grace is active until{" "}
          {new Date(decision.expiresAt).toLocaleString()}. Local evidence remains
          available and unchanged.
        </div>
      ) : null}
      {showOptional ? (
        <OptionalUpdateBanner
          actions={actions}
          onRemind={() => {
            window.localStorage.setItem(
              `${OPTIONAL_UPDATE_STORAGE_PREFIX}${optionalPolicy.latestVersion}`,
              `remind:${Date.now() + 24 * 60 * 60 * 1000}`,
            );
            setDismissalRevision((value) => value + 1);
          }}
          onSkip={() => {
            window.localStorage.setItem(
              `${OPTIONAL_UPDATE_STORAGE_PREFIX}${optionalPolicy.latestVersion}`,
              "skip",
            );
            setDismissalRevision((value) => value + 1);
          }}
          policy={optionalPolicy}
        />
      ) : null}
      {children}
      {diagnostics ? (
        <DiagnosticsDialog
          diagnostics={diagnostics}
          onClose={() => setDiagnostics(null)}
        />
      ) : null}
    </>
  );
}
