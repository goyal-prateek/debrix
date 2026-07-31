import * as Dialog from "@radix-ui/react-dialog";
import { BookOpen, X } from "lucide-react";
import { investigationStatePresentation } from "../lib/failureStatePresentation";
import type { FailureDetail } from "../lib/types";
import { FailureNotebook } from "./FailureNotebook";
import { FailureStateSummary } from "./FailureStateSummary";
import { Button } from "./ui/Button";

type Props = {
  open: boolean;
  detail: FailureDetail;
  onOpenChange: (open: boolean) => void;
  onBeforeClose: () => Promise<boolean>;
  onDetailChange: (detail: FailureDetail) => void;
  onReload: () => Promise<FailureDetail>;
  registerBeforeLeave: (guard: (() => Promise<boolean>) | null) => void;
};

export function InvestigationDrawer({
  open,
  detail,
  onOpenChange,
  onBeforeClose,
  onDetailChange,
  onReload,
  registerBeforeLeave,
}: Props) {
  const requestClose = () => {
    void onBeforeClose().then((ready) => {
      if (ready) onOpenChange(false);
    });
  };

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(true);
        else requestClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-overlay backdrop-blur-[1px]" />
        <Dialog.Content
          className="fixed inset-y-0 right-0 z-50 flex w-[min(48rem,94vw)] flex-col border-l border-border bg-bg shadow-high outline-none"
          onEscapeKeyDown={(event) => {
            event.preventDefault();
            requestClose();
          }}
          onPointerDownOutside={(event) => {
            event.preventDefault();
            requestClose();
          }}
        >
          <div className="flex shrink-0 items-start justify-between gap-3 border-b border-border bg-panel px-4 py-3">
            <div>
              <Dialog.Title className="flex items-center gap-2 text-sm font-semibold text-fg">
                <BookOpen size={16} aria-hidden />
                Investigation
              </Dialog.Title>
              <Dialog.Description className="mt-1 text-xs text-muted-foreground">
                Details, notes, hypotheses, plans, and activity stay available
                throughout the workflow.
              </Dialog.Description>
            </div>
            <Button
              size="icon"
              variant="ghost"
              aria-label="Close Investigation"
              onClick={requestClose}
            >
              <X size={16} aria-hidden />
            </Button>
          </div>
          <div className="shrink-0 border-b border-border bg-bg px-4 py-3">
            <FailureStateSummary
              headingId="investigation-state-heading"
              state={investigationStatePresentation(detail.failure.status)}
            />
          </div>
          <div className="min-h-0 flex-1 overflow-hidden">
            <FailureNotebook
              detail={detail}
              onDetailChange={onDetailChange}
              onReload={onReload}
              registerBeforeLeave={registerBeforeLeave}
            />
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
