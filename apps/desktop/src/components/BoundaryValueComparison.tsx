import * as Dialog from "@radix-ui/react-dialog";
import { Maximize2, X } from "lucide-react";
import {
  boundaryLiveLabel,
  boundaryRecordedLabel,
  boundarySubjectLabel,
  messageSummary,
  provenanceBadgeLabel,
} from "../lib/branchBoundaryUi";
import { presentPayload } from "../lib/payloadPresentation";
import type {
  BranchBoundaryKind,
  BranchBoundaryRule,
  BranchDecision,
} from "../lib/types";
import { Badge } from "./ui/Badge";
import { Button } from "./ui/Button";

type Props = {
  boundaryKind: BranchBoundaryKind;
  rule: BranchBoundaryRule;
  decision: BranchDecision | null;
};

function formattedValue(value: unknown): string {
  const serialized = JSON.stringify(value);
  return serialized === undefined
    ? String(value)
    : presentPayload(serialized, true).text;
}

function missingDecision(
  boundaryKind: BranchBoundaryKind,
): string {
  return {
    input: "No input decision has been recorded.",
    messages: "No message decision has been recorded.",
    model_output: "No model-output decision has been recorded.",
    result: "No selected-boundary decision has been recorded.",
    error: "No selected-boundary decision has been recorded.",
  }[boundaryKind];
}

function ValueCards({
  boundaryKind,
  rule,
  decision,
  expanded = false,
}: Props & { expanded?: boolean }) {
  const messageBoundary = boundaryKind === "messages";
  const descriptorBoundary =
    boundaryKind === "input" || messageBoundary;
  const cardClass =
    "min-w-0 overflow-hidden rounded border border-border bg-inset p-3";
  const valueClass = `mt-3 overflow-auto whitespace-pre-wrap break-all font-mono text-[11px] leading-5 text-fg ${
    expanded ? "max-h-[calc(100vh-13rem)]" : "max-h-64"
  }`;

  return (
    <div
      className={
        expanded
          ? "grid min-w-0 gap-3 min-[72rem]:grid-cols-2"
          : "grid min-w-0 gap-3"
      }
    >
      <article className={cardClass}>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Badge tone="recorded">Recorded</Badge>
          <span className="text-[10px] text-muted-foreground">
            {boundaryRecordedLabel(boundaryKind)}
          </span>
          {messageBoundary && messageSummary(rule.recordedValue) ? (
            <span className="text-[10px] text-muted-foreground">
              {messageSummary(rule.recordedValue)}
            </span>
          ) : null}
        </div>
        <pre className={valueClass}>{formattedValue(rule.recordedValue)}</pre>
      </article>

      <article className={cardClass}>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Badge
            tone={
              decision?.provenance === "edited"
                ? "edited"
                : decision?.provenance === "recorded"
                  ? "recorded"
                  : "neutral"
            }
          >
            {decision?.provenance
              ? provenanceBadgeLabel(decision.provenance)
              : "Unresolved"}
          </Badge>
          <span className="text-[10px] text-muted-foreground">
            {boundarySubjectLabel(boundaryKind)}
          </span>
          {decision ? (
            <span className="inline-flex shrink-0 items-center gap-1.5 text-[10px] font-medium text-live-foreground">
              <span
                className="h-1.5 w-1.5 rounded-full bg-live"
                aria-hidden
              />
              {boundaryLiveLabel(boundaryKind)}
            </span>
          ) : null}
        </div>
        <pre className={valueClass}>
          {decision
            ? formattedValue(decision.payload)
            : missingDecision(boundaryKind)}
        </pre>
        {descriptorBoundary ? (
          <p className="mt-3 border-t border-border pt-2 text-[10px] text-muted-foreground">
            {messageBoundary ? "Message descriptor" : "Parameter descriptor"} ·{" "}
            <span className="font-mono text-fg">
              {messageBoundary
                ? "role-locked list"
                : `${
                    Array.isArray(rule.descriptor.parameters)
                      ? rule.descriptor.parameters.length
                      : 0
                  } parameters`}{" "}
              · JSON {String(rule.descriptor.jsonKind ?? "object")}
            </span>
          </p>
        ) : null}
      </article>
    </div>
  );
}

export function BoundaryValueComparison({
  boundaryKind,
  rule,
  decision,
}: Props) {
  return (
    <Dialog.Root>
      <section>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
            Selected boundary values
          </h3>
          <Dialog.Trigger asChild>
            <Button size="sm" variant="ghost">
              <Maximize2 size={13} aria-hidden />
              Expand comparison
            </Button>
          </Dialog.Trigger>
        </div>
        <div className="mt-2">
          <ValueCards
            boundaryKind={boundaryKind}
            rule={rule}
            decision={decision}
          />
        </div>
      </section>

      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-[var(--z-modal)] bg-overlay backdrop-blur-[1px]" />
        <Dialog.Content className="fixed inset-4 z-[calc(var(--z-modal)+1)] flex min-w-0 flex-col overflow-hidden rounded-lg border border-border bg-panel shadow-high outline-none sm:inset-6">
          <header className="flex shrink-0 items-start justify-between gap-3 border-b border-border px-4 py-3">
            <div>
              <Dialog.Title className="text-sm font-semibold text-fg">
                Selected boundary values
              </Dialog.Title>
              <Dialog.Description className="mt-1 text-xs text-muted-foreground">
                Compare the recorded boundary with the controlled decision.
              </Dialog.Description>
            </div>
            <Dialog.Close asChild>
              <Button size="icon" variant="ghost" aria-label="Close comparison">
                <X size={16} aria-hidden />
              </Button>
            </Dialog.Close>
          </header>
          <div className="min-h-0 min-w-0 flex-1 overflow-auto p-4">
            <ValueCards
              boundaryKind={boundaryKind}
              rule={rule}
              decision={decision}
              expanded
            />
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
