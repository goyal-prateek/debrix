import * as Dialog from "@radix-ui/react-dialog";
import type { AddMockFromSpan } from "./SpanDetail";
import { SpanDetail } from "./SpanDetail";
import type {
  FailurePayloadChunk,
  SpanDetail as SpanDetailData,
} from "../lib/types";

type Props = {
  open: boolean;
  detail: SpanDetailData | null;
  loading: boolean;
  onClose: () => void;
  onAddMock?: (from: AddMockFromSpan) => void;
  evidenceMode?: "live" | "recorded";
  payloadLoader?: (
    blobRef: string,
    offset: number,
    limit: number,
  ) => Promise<FailurePayloadChunk>;
  onEvidenceError?: (error: unknown) => void;
};

export function InspectorDrawer({
  open,
  detail,
  loading,
  onClose,
  onAddMock,
  evidenceMode,
  payloadLoader,
  onEvidenceError,
}: Props) {
  return (
    <Dialog.Root open={open} onOpenChange={(next) => !next && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[var(--z-drawer)] bg-overlay" />
        <Dialog.Content className="fixed inset-y-0 right-0 z-[calc(var(--z-drawer)+1)] flex w-[min(29rem,88vw)] flex-col border-l border-border bg-panel shadow-high outline-none">
          <Dialog.Title className="sr-only">Evidence inspector</Dialog.Title>
          <Dialog.Description className="sr-only">
            Details and captured evidence for the selected span.
          </Dialog.Description>
          <SpanDetail
            detail={detail}
            loading={loading}
            onClose={onClose}
            onAddMock={onAddMock}
            evidenceMode={evidenceMode}
            payloadLoader={payloadLoader}
            onEvidenceError={onEvidenceError}
          />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
