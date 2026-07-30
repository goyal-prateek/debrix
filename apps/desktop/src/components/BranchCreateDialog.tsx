import * as Dialog from "@radix-ui/react-dialog";
import { invoke } from "@tauri-apps/api/core";
import { Braces, GitBranch, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  coerceFailureServiceError,
  presentFailureError,
  presentUnknownFailureError,
  type FailureErrorPresentation,
} from "../lib/failureUi";
import {
  boundaryMoment,
  messageSummary,
} from "../lib/branchBoundaryUi";
import type {
  BranchBoundaryCandidate,
  BranchBoundaryPreview,
  BranchId,
  ControlledBranch,
  FailureId,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

type Props = {
  open: boolean;
  failureId: FailureId;
  parentBranchId: BranchId | null;
  baselineLabel: string;
  onClose: () => void;
  onCreated: (branch: ControlledBranch) => Promise<void> | void;
  returnFocusElement?: HTMLElement | null;
  previewOverride?: BranchBoundaryPreview;
  createOverride?: () => Promise<ControlledBranch>;
};

const fieldClass =
  "mt-1 w-full rounded-md border border-input bg-control px-2.5 text-xs text-fg outline-none transition-colors duration-150 placeholder:text-muted-foreground focus:border-ring focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring motion-reduce:transition-none";

function safeError(value: unknown): FailureErrorPresentation {
  const structured = coerceFailureServiceError(value);
  return structured
    ? presentFailureError(structured)
    : presentUnknownFailureError();
}

function candidateKey(candidate: BranchBoundaryCandidate): string {
  return `${candidate.spanId}:${candidate.boundaryKind}`;
}

export function BranchCreateDialog({
  open,
  failureId,
  parentBranchId,
  baselineLabel,
  onClose,
  onCreated,
  returnFocusElement,
  previewOverride,
  createOverride,
}: Props) {
  const returnFocusRef = useRef<HTMLElement | null>(null);
  const constantsInputRef = useRef<HTMLTextAreaElement | null>(null);
  const [preview, setPreview] = useState<BranchBoundaryPreview | null>(null);
  const [selectedBoundaryKey, setSelectedBoundaryKey] = useState("");
  const [title, setTitle] = useState("");
  const [hypothesis, setHypothesis] = useState("");
  const [changeSummary, setChangeSummary] = useState("");
  const [constantsJson, setConstantsJson] = useState("{}");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<FailureErrorPresentation | null>(null);

  useEffect(() => {
    if (!open) return;
    setPreview(null);
    setSelectedBoundaryKey("");
    setTitle("");
    setHypothesis("");
    setChangeSummary("");
    setConstantsJson("{}");
    setError(null);
    if (previewOverride) {
      setPreview(previewOverride);
      setSelectedBoundaryKey(
        previewOverride.candidates[0]
          ? candidateKey(previewOverride.candidates[0])
          : "",
      );
      setBusy(false);
      return;
    }
    setBusy(true);
    void invoke<BranchBoundaryPreview>("preview_branch_boundaries", {
      input: { failureId, parentBranchId },
    })
      .then((value) => {
        setPreview(value);
        setSelectedBoundaryKey(
          value.candidates[0] ? candidateKey(value.candidates[0]) : "",
        );
      })
      .catch((value) => setError(safeError(value)))
      .finally(() => setBusy(false));
  }, [failureId, open, parentBranchId, previewOverride]);

  const candidate = useMemo(
    () =>
      preview?.candidates.find(
        (value) => candidateKey(value) === selectedBoundaryKey,
      ),
    [preview?.candidates, selectedBoundaryKey],
  );

  const closeDialog = () => {
    const returnTarget = returnFocusElement ?? returnFocusRef.current;
    onClose();
    if (returnTarget) {
      window.requestAnimationFrame(() => {
        returnTarget.focus();
        returnFocusRef.current = null;
      });
    }
  };

  const create = async () => {
    if (!candidate) {
      setError({
        title: "Select a captured boundary",
        message:
          "Choose one eligible Tool, MCP, or LLM boundary before creating.",
        retryable: true,
      });
      return;
    }
    let constants: unknown;
    try {
      constants = JSON.parse(constantsJson);
      if (
        typeof constants !== "object" ||
        constants === null ||
        Array.isArray(constants)
      ) {
        throw new Error();
      }
    } catch {
      setError({
        title: "Constants must be a JSON object",
        message: "Use an object such as {\"region\":\"us-east\"}.",
        retryable: true,
      });
      window.requestAnimationFrame(() => constantsInputRef.current?.focus());
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const branch = createOverride
        ? await createOverride()
        : await invoke<ControlledBranch>("create_controlled_branch", {
            input: {
              failureId,
              parentBranchId,
              selectedSpanId: candidate.spanId,
              selectedBoundaryKind: candidate.boundaryKind,
              title,
              hypothesis,
              changeSummary: changeSummary.trim() || null,
              constants,
            },
          });
      await onCreated(branch);
      closeDialog();
    } catch (value) {
      setError(safeError(value));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && closeDialog()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[var(--z-modal)] bg-overlay" />
        <Dialog.Content
          className="fixed left-1/2 top-1/2 z-[calc(var(--z-modal)+1)] max-h-[calc(100vh-2rem)] w-[min(44rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 overflow-auto rounded-lg border border-border-strong bg-panel shadow-high outline-none"
          onOpenAutoFocus={() => {
            returnFocusRef.current =
              returnFocusElement ??
              (document.activeElement instanceof HTMLElement
                ? document.activeElement
                : null);
          }}
          onCloseAutoFocus={(event) => {
            if (!returnFocusRef.current) return;
            event.preventDefault();
            returnFocusRef.current.focus();
            returnFocusRef.current = null;
          }}
        >
          <div className="sticky top-0 z-10 flex items-start justify-between gap-3 border-b border-border bg-panel px-4 py-3">
            <div>
              <Dialog.Title className="flex items-center gap-2 text-sm font-semibold text-fg">
                <GitBranch size={15} className="text-primary" aria-hidden />
                Branch from {baselineLabel}
              </Dialog.Title>
              <Dialog.Description className="mt-1 text-xs leading-5 text-muted-foreground">
                Select a complete captured input, message, or return boundary.
                Creation preserves a Draft; arming is a separate action.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <Button size="icon" variant="ghost" aria-label="Close branch dialog">
                <X size={15} aria-hidden />
              </Button>
            </Dialog.Close>
          </div>

          <div className="space-y-4 p-4">
            {error ? (
              <StatusBanner tone={error.retryable ? "warning" : "failure"}>
                <p className="font-medium">{error.title}</p>
                <p className="mt-1 text-xs">{error.message}</p>
              </StatusBanner>
            ) : null}

            <label className="block text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Captured boundary
              <select
                value={selectedBoundaryKey}
                disabled={busy || !preview?.candidates.length}
                className={`${fieldClass} h-9 normal-case tracking-normal`}
                onChange={(event) =>
                  setSelectedBoundaryKey(event.currentTarget.value)
                }
              >
                {preview?.candidates.map((value) => (
                  <option
                    key={candidateKey(value)}
                    value={candidateKey(value)}
                  >
                    #{value.sequenceIndex + 1}{" "}
                    {boundaryMoment(value.boundaryKind)}{" "}
                    · {value.operationKind} ·{" "}
                    {value.operationServer
                      ? `${value.operationServer}/`
                      : ""}
                    {value.operationName}
                  </option>
                ))}
              </select>
            </label>

            {candidate ? (
              <div className="rounded-md border border-border bg-inset p-3">
                <div className="flex flex-wrap items-center gap-2">
                  <Badge
                    tone={candidate.boundaryKind === "error" ? "failed" : "recorded"}
                  >
                    {candidate.boundaryKind.replace("_", " ")} ·{" "}
                    {boundaryMoment(candidate.boundaryKind)}
                  </Badge>
                  <Badge tone="live">Full payload</Badge>
                  <span className="font-mono text-[11px] text-muted-foreground">
                    sequence {candidate.sequenceIndex}
                  </span>
                  {candidate.agentScope ? (
                    <span className="text-[11px] text-muted-foreground">
                      Agent: {candidate.agentScope}
                    </span>
                  ) : null}
                  {candidate.boundaryKind === "messages" &&
                  messageSummary(candidate.recordedValue) ? (
                    <span className="text-[11px] text-muted-foreground">
                      {messageSummary(candidate.recordedValue)}
                    </span>
                  ) : null}
                </div>
                <pre className="mt-2 max-h-44 overflow-auto whitespace-pre-wrap font-mono text-[11px] leading-5 text-fg">
                  {JSON.stringify(candidate.recordedValue, null, 2)}
                </pre>
                <dl className="mt-2 flex flex-wrap gap-x-4 gap-y-1 border-t border-border pt-2 text-[10px] text-muted-foreground">
                  <div>
                    <dt className="inline uppercase tracking-wider">
                      {candidate.boundaryKind === "input"
                        ? "Parameters "
                        : candidate.boundaryKind === "messages"
                          ? "Descriptor "
                          : "Envelope "}
                    </dt>
                    <dd className="inline font-mono text-fg">
                      {candidate.boundaryKind === "input"
                        ? Array.isArray(candidate.descriptor.parameters)
                          ? candidate.descriptor.parameters.length
                          : "shape only"
                        : candidate.boundaryKind === "messages"
                          ? "role-locked list"
                        : String(
                            candidate.descriptor.envelopeKind ?? "unknown",
                          )}
                    </dd>
                  </div>
                  <div>
                    <dt className="inline uppercase tracking-wider">JSON type </dt>
                    <dd className="inline font-mono text-fg">
                      {String(candidate.descriptor.jsonKind ?? "unknown")}
                    </dd>
                  </div>
                </dl>
              </div>
            ) : (
              <div className="rounded-md border border-dashed border-border p-5 text-center text-xs text-muted-foreground">
                {busy
                  ? "Loading captured boundaries…"
                  : "This baseline has no eligible complete Tool, MCP, or LLM boundary."}
              </div>
            )}

            <div className="grid gap-3 sm:grid-cols-2">
              <label className="block text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                Branch title
                <input
                  autoFocus
                  value={title}
                  onChange={(event) => setTitle(event.currentTarget.value)}
                  className={`${fieldClass} h-9 normal-case tracking-normal`}
                  placeholder={
                    candidate?.boundaryKind === "input"
                      ? "Try different operation arguments"
                      : candidate?.boundaryKind === "messages"
                        ? "Try different provider messages"
                        : candidate?.boundaryKind === "model_output"
                          ? "Try a different assistant response"
                          : "Try a different returned result"
                  }
                  maxLength={200}
                />
              </label>
              <label className="block text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
                Changed variable
                <input
                  value={changeSummary}
                  onChange={(event) =>
                    setChangeSummary(event.currentTarget.value)
                  }
                  className={`${fieldClass} h-9 normal-case tracking-normal`}
                  placeholder="Optional concise summary"
                  maxLength={50_000}
                />
              </label>
            </div>

            <label className="block text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Hypothesis
              <textarea
                rows={4}
                value={hypothesis}
                onChange={(event) => setHypothesis(event.currentTarget.value)}
                className={`${fieldClass} resize-y py-2 font-sans text-xs leading-5 normal-case tracking-normal`}
                placeholder={
                  candidate?.boundaryKind === "input"
                    ? "If these arguments change, the live operation should…"
                    : candidate?.boundaryKind === "messages"
                      ? "If these message values change, the provider should…"
                      : candidate?.boundaryKind === "model_output"
                        ? "If this assistant response changes, the downstream agent should…"
                        : "If this result changes, the downstream agent should…"
                }
                maxLength={50_000}
              />
            </label>

            <label className="block text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Experiment constants (JSON object)
              <span className="mt-1 block text-[11px] font-normal normal-case tracking-normal text-muted-foreground">
                Saved with the experiment for comparison and audit. These do
                not prefill or apply the breakpoint edit.
              </span>
              <span className="relative mt-1 block">
                <Braces
                  size={14}
                  className="absolute right-2 top-2 text-muted-foreground"
                  aria-hidden
                />
                <textarea
                  ref={constantsInputRef}
                  rows={3}
                  value={constantsJson}
                  onChange={(event) =>
                    setConstantsJson(event.currentTarget.value)
                  }
                  className={`${fieldClass} mt-0 resize-y py-2 pr-8 font-mono text-xs leading-5 normal-case tracking-normal`}
                  spellCheck={false}
                />
              </span>
            </label>
          </div>

          <div className="sticky bottom-0 flex justify-end gap-2 border-t border-border bg-panel px-4 py-3">
            <Dialog.Close asChild>
              <Button variant="ghost" disabled={busy}>
                Cancel
              </Button>
            </Dialog.Close>
            <Button
              disabled={
                busy ||
                !candidate ||
                !selectedBoundaryKey ||
                !title.trim() ||
                !hypothesis.trim()
              }
              onClick={() => void create()}
            >
              <GitBranch size={14} aria-hidden />
              Create Draft
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
