import * as Dialog from "@radix-ui/react-dialog";
import { X } from "lucide-react";
import type {
  ActualChangeRevision,
  ActualChangeType,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";
import { StatusBanner } from "./ui/StatusBanner";

export type ActualChangeDraft = {
  changeType: ActualChangeType;
  reference: string;
  summary: string;
  details: string;
  revision: string;
  digest: string;
};

type Props = {
  open: boolean;
  draft: ActualChangeDraft;
  currentRevision: ActualChangeRevision | null;
  fixed: boolean;
  busy: boolean;
  saving: boolean;
  error: string | null;
  onOpenChange: (open: boolean) => void;
  onDraftChange: (draft: ActualChangeDraft) => void;
  onSave: () => void;
};

const inputClass =
  "h-9 w-full rounded border border-border-strong bg-control px-3 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
const textareaClass =
  "min-h-28 w-full resize-y rounded border border-border-strong bg-control px-3 py-2 text-sm text-fg outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";

function label(value: string): string {
  return value
    .replace(/_/g, " ")
    .replace(/^./, (letter) => letter.toUpperCase());
}

export function ActualChangeDialog({
  open,
  draft,
  currentRevision,
  fixed,
  busy,
  saving,
  error,
  onOpenChange,
  onDraftChange,
  onSave,
}: Props) {
  const update = <Key extends keyof ActualChangeDraft>(
    key: Key,
    value: ActualChangeDraft[Key],
  ) => onDraftChange({ ...draft, [key]: value });

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (!busy || next) onOpenChange(next);
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[var(--z-modal)] bg-overlay backdrop-blur-[1px]" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-[calc(var(--z-modal)+1)] flex max-h-[calc(100vh-3rem)] w-[min(46rem,calc(100vw-2rem))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-lg border border-border bg-panel shadow-high outline-none">
          <header className="flex shrink-0 items-start justify-between gap-3 border-b border-border px-4 py-3">
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <Dialog.Title className="text-sm font-semibold text-fg">
                  {currentRevision
                    ? "Review actual change"
                    : "Record actual change"}
                </Dialog.Title>
                {currentRevision ? (
                  <Badge tone="recorded">
                    {label(currentRevision.changeType)} · r
                    {currentRevision.revision}
                  </Badge>
                ) : null}
              </div>
              <Dialog.Description className="mt-1 text-xs leading-5 text-muted-foreground">
                Record the project-owned source, prompt, schema, model, tool, or
                policy revision that the no-override run will verify.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <Button
                size="icon"
                variant="ghost"
                aria-label="Close actual change editor"
                disabled={busy}
              >
                <X size={16} aria-hidden />
              </Button>
            </Dialog.Close>
          </header>

          <form
            className="min-h-0 overflow-y-auto p-4"
            onSubmit={(event) => {
              event.preventDefault();
              onSave();
            }}
          >
            {error ? (
              <StatusBanner tone="failure" className="mb-3">
                {error}
              </StatusBanner>
            ) : null}

            <div className="grid gap-3 sm:grid-cols-2">
              <label>
                <span className="mb-1 block text-xs font-medium text-fg">
                  Type
                </span>
                <select
                  className={inputClass}
                  value={draft.changeType}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    update(
                      "changeType",
                      event.currentTarget.value as ActualChangeType,
                    )
                  }
                >
                  {(
                    [
                      "source",
                      "prompt",
                      "schema",
                      "tool",
                      "model",
                      "policy",
                      "other",
                    ] as const
                  ).map((value) => (
                    <option key={value} value={value}>
                      {label(value)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                <span className="mb-1 block text-xs font-medium text-fg">
                  Project-owned reference
                </span>
                <input
                  className={inputClass}
                  value={draft.reference}
                  maxLength={2_000}
                  required
                  disabled={fixed || busy}
                  placeholder="src/agent.py, commit, PR, or revision ID"
                  onChange={(event) =>
                    update("reference", event.currentTarget.value)
                  }
                />
              </label>
              <label className="sm:col-span-2">
                <span className="mb-1 block text-xs font-medium text-fg">
                  Summary
                </span>
                <input
                  className={inputClass}
                  value={draft.summary}
                  maxLength={500}
                  required
                  disabled={fixed || busy}
                  placeholder="What changed in the production agent?"
                  onChange={(event) =>
                    update("summary", event.currentTarget.value)
                  }
                />
              </label>
              <label className="sm:col-span-2">
                <span className="mb-1 block text-xs font-medium text-fg">
                  Details{" "}
                  <span className="font-normal text-muted-foreground">
                    (optional)
                  </span>
                </span>
                <textarea
                  className={textareaClass}
                  value={draft.details}
                  maxLength={50_000}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    update("details", event.currentTarget.value)
                  }
                />
              </label>
              <label>
                <span className="mb-1 block text-xs font-medium text-fg">
                  Revision{" "}
                  <span className="font-normal text-muted-foreground">
                    (optional)
                  </span>
                </span>
                <input
                  className={inputClass}
                  value={draft.revision}
                  maxLength={500}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    update("revision", event.currentTarget.value)
                  }
                />
              </label>
              <label>
                <span className="mb-1 block text-xs font-medium text-fg">
                  SHA-256{" "}
                  <span className="font-normal text-muted-foreground">
                    (optional)
                  </span>
                </span>
                <input
                  className={`${inputClass} font-mono`}
                  value={draft.digest}
                  maxLength={64}
                  disabled={fixed || busy}
                  onChange={(event) =>
                    update("digest", event.currentTarget.value)
                  }
                />
              </label>
            </div>

            <footer className="mt-4 flex flex-wrap justify-end gap-2 border-t border-border pt-3">
              <Dialog.Close asChild>
                <Button variant="ghost" disabled={busy}>
                  Close
                </Button>
              </Dialog.Close>
              <Button type="submit" disabled={fixed || busy}>
                {saving ? "Saving…" : "Save actual change"}
              </Button>
            </footer>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
