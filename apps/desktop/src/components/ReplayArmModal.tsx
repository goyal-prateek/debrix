import * as Dialog from "@radix-ui/react-dialog";
import { useEffect, useState } from "react";
import type {
  FailureReproductionPreviewEntry,
  ReplayMode,
  ReplayTapeEntry,
} from "../lib/types";

type Props = {
  open: boolean;
  hasLlmTape: boolean;
  advancedReplayEnabled: boolean;
  loading: boolean;
  llmEntries: Array<ReplayTapeEntry | FailureReproductionPreviewEntry>;
  title?: string;
  description?: string;
  confirmLabel?: string;
  onClose: () => void;
  onConfirm: (mode: ReplayMode, llmEnabledSpanIds: string[] | null) => void;
  onLoadLlmPreview: () => Promise<void>;
};

export function ReplayArmModal({
  open,
  hasLlmTape,
  advancedReplayEnabled,
  loading,
  llmEntries,
  onClose,
  onConfirm,
  onLoadLlmPreview,
  title = "Arm Deterministic Replay",
  description = "Re-run your agent while Debrix feeds recorded tool outputs. Tools + LLM can also pin specific LLM responses.",
  confirmLabel = "Arm replay",
}: Props) {
  const [mode, setMode] = useState<ReplayMode>("tools_only");
  const [checked, setChecked] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!open) return;
    setMode("tools_only");
    setChecked({});
  }, [open]);

  useEffect(() => {
    if (!open || mode !== "with_llm") return;
    void onLoadLlmPreview();
  }, [open, mode, onLoadLlmPreview]);

  useEffect(() => {
    if (mode !== "with_llm" || llmEntries.length === 0) return;
    const next: Record<string, boolean> = {};
    for (const e of llmEntries) {
      const id = e.spanId ?? String(e.sequenceIndex);
      next[id] = true;
    }
    setChecked(next);
  }, [llmEntries, mode]);

  if (!open) return null;

  const showLlmOption = advancedReplayEnabled && hasLlmTape;
  const entryIds = llmEntries.map((e) => e.spanId ?? String(e.sequenceIndex));
  const pinnedIds = entryIds.filter((id) => checked[id]);
  const allPinned =
    entryIds.length > 0 && entryIds.every((id) => checked[id]);
  const somePinned = pinnedIds.length > 0 && !allPinned;

  return (
    <Dialog.Root
      open
      onOpenChange={(next) => {
        if (!next && !loading) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-overlay" />
        <Dialog.Content
          className="fixed left-1/2 top-1/2 z-[51] w-[min(28rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-border-strong bg-bg shadow-xl outline-none"
          onEscapeKeyDown={(event) => {
            if (loading) event.preventDefault();
          }}
          onPointerDownOutside={(event) => {
            if (loading) event.preventDefault();
          }}
        >
          <div className="flex items-center justify-between border-b border-border px-4 py-3">
            <Dialog.Title className="text-sm font-medium text-fg">
              {title}
            </Dialog.Title>
            <Dialog.Close asChild>
              <button
                type="button"
                disabled={loading}
                className="rounded px-2 py-1 text-sm text-muted-foreground hover:bg-surface-hover hover:text-fg disabled:opacity-50"
                aria-label="Close"
              >
                ×
              </button>
            </Dialog.Close>
          </div>

          <div className="space-y-3 px-4 py-3">
            <Dialog.Description className="text-xs text-muted-foreground">
              {description}
            </Dialog.Description>

          <fieldset className="space-y-2">
            <legend className="text-[10px] uppercase tracking-wider text-muted-foreground">
              Mode
            </legend>
            <label className="flex cursor-pointer items-start gap-2 text-sm text-fg">
              <input
                type="radio"
                name="replay-mode"
                checked={mode === "tools_only"}
                onChange={() => setMode("tools_only")}
                className="mt-1"
              />
              <span>
                <span className="font-medium">Tools only</span>
                <span className="mt-0.5 block text-xs text-muted-foreground">
                  Replay tool/MCP tape; LLM stays live.
                </span>
              </span>
            </label>
            <label
              className={`flex items-start gap-2 text-sm ${
                showLlmOption
                  ? "cursor-pointer text-fg"
                  : "cursor-not-allowed text-muted-foreground opacity-60"
              }`}
            >
              <input
                type="radio"
                name="replay-mode"
                checked={mode === "with_llm"}
                disabled={!showLlmOption}
                onChange={() => setMode("with_llm")}
                className="mt-1"
              />
              <span>
                <span className="font-medium">Tools + LLM</span>
                <span className="mt-0.5 block text-xs text-muted-foreground">
                  {!advancedReplayEnabled
                    ? "Advanced replay is disabled in settings."
                    : !hasLlmTape
                      ? "This trace has no recorded LLM responses."
                      : "Pin which LLM calls to stub; unpinned calls stay live."}
                </span>
              </span>
            </label>
          </fieldset>

          {mode === "with_llm" && showLlmOption ? (
            <div className="rounded border border-border bg-bg-elevated px-3 py-2">
              <span className="text-[10px] uppercase tracking-wider text-muted-foreground">
                Pin LLM calls
              </span>
              {loading && llmEntries.length === 0 ? (
                <p className="mt-2 text-xs text-muted-foreground">Loading LLM tape…</p>
              ) : (
                <div className="mt-2 space-y-1.5">
                  <label className="flex cursor-pointer items-center gap-2 text-xs text-fg">
                    <input
                      type="checkbox"
                      checked={allPinned}
                      ref={(el) => {
                        if (el) el.indeterminate = somePinned;
                      }}
                      onChange={() => {
                        const nextOn = !allPinned;
                        const next: Record<string, boolean> = {};
                        for (const id of entryIds) next[id] = nextOn;
                        setChecked(next);
                      }}
                    />
                    <span className="font-medium">
                      {allPinned ? "Deselect all" : "Select all"}
                    </span>
                  </label>
                  <ul className="max-h-48 space-y-1.5 overflow-auto border-t border-border pt-1.5">
                    {llmEntries.map((e, i) => {
                      const id = e.spanId ?? String(e.sequenceIndex);
                      return (
                        <li key={id}>
                          <label className="flex cursor-pointer gap-2 text-xs text-fg">
                            <input
                              type="checkbox"
                              checked={checked[id] ?? true}
                              onChange={(ev) =>
                                setChecked((prev) => ({
                                  ...prev,
                                  [id]: ev.target.checked,
                                }))
                              }
                              className="mt-0.5"
                            />
                            <span className="min-w-0">
                              <span className="font-mono text-muted-foreground">
                                #{i + 1} {e.name}
                              </span>
                              <span className="mt-0.5 block truncate text-fg">
                                {e.preview ||
                                  ("outputJson" in e
                                    ? e.outputJson.slice(0, 80)
                                    : "Recorded LLM response")}
                              </span>
                            </span>
                          </label>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}
            </div>
          ) : null}
          </div>

          <div className="flex justify-end gap-2 border-t border-border px-4 py-3">
            <Dialog.Close asChild>
              <button
                type="button"
                disabled={loading}
                className="cursor-pointer rounded border border-border px-3 py-1.5 text-[11px] text-muted-foreground hover:border-border-hover hover:text-fg disabled:opacity-50"
              >
                Cancel
              </button>
            </Dialog.Close>
            <button
              type="button"
              disabled={
                loading ||
                (mode === "with_llm" &&
                  (llmEntries.length === 0 || pinnedIds.length === 0))
              }
              onClick={() =>
                onConfirm(
                  mode,
                  mode === "with_llm" ? pinnedIds : null,
                )
              }
              className="cursor-pointer rounded border border-ring/40 bg-accent/15 px-3 py-1.5 text-[11px] text-fg hover:bg-accent/25 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {confirmLabel}
            </button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
