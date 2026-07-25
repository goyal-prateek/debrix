import * as Dialog from "@radix-ui/react-dialog";
import { AlertTriangle, X } from "lucide-react";
import { useRef } from "react";
import { Button } from "./ui/Button";

type Props = {
  open: boolean;
  busy: boolean;
  marksTraceFailed: boolean;
  onCancel: () => void;
  onContinue: () => void;
};

export function PromoteFailureDialog({
  open,
  busy,
  marksTraceFailed,
  onCancel,
  onContinue,
}: Props) {
  const cancelRef = useRef<HTMLButtonElement>(null);

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (!next && !busy) onCancel();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-overlay" />
        <Dialog.Content
          className="fixed top-1/2 left-1/2 z-50 w-[calc(100%-2rem)] max-w-md -translate-x-1/2 -translate-y-1/2 rounded-lg border border-warning-border bg-bg shadow-xl focus:outline-none"
          onEscapeKeyDown={(event) => {
            if (busy) event.preventDefault();
          }}
          onPointerDownOutside={(event) => {
            if (busy) event.preventDefault();
          }}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            cancelRef.current?.focus();
          }}
        >
          <div className="flex items-start gap-3 border-b border-border px-4 py-3">
            <span className="mt-0.5 rounded-full bg-warning-bg p-1.5 text-warning-fg">
              <AlertTriangle size={16} aria-hidden />
            </span>
            <div className="min-w-0 flex-1">
              <Dialog.Title className="text-sm font-semibold text-fg">
                Save trace as a Failure?
              </Dialog.Title>
              <Dialog.Description className="mt-1 text-xs leading-5 text-muted-foreground">
                Continuing creates a persistent Failure and freezes a
                point-in-time copy of this trace&apos;s evidence. The original
                trace remains available in Traces.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <button
                type="button"
                disabled={busy}
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-surface-hover hover:text-fg disabled:cursor-not-allowed disabled:opacity-50"
                aria-label="Cancel promotion"
              >
                <X size={16} aria-hidden />
              </button>
            </Dialog.Close>
          </div>

          <div className="space-y-3 px-4 py-4">
            {marksTraceFailed ? (
              <div className="border border-warning-border bg-warning-bg px-3 py-2 text-xs leading-5 text-warning-fg">
                This trace is not currently failed. Continuing will mark it
                failed before the immutable evidence snapshot is created.
              </div>
            ) : null}
            <p className="text-xs text-muted-foreground">
              Failure snapshots cannot be edited or partially deleted later.
            </p>
          </div>

          <div className="flex justify-end gap-2 border-t border-border px-4 py-3">
            <Dialog.Close asChild>
              <Button ref={cancelRef} variant="secondary" size="sm" disabled={busy}>
                Cancel
              </Button>
            </Dialog.Close>
            <Button
              variant="primary"
              size="sm"
              disabled={busy}
              onClick={onContinue}
            >
              {busy ? "Saving…" : "Continue"}
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
