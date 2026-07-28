import { ChevronDown } from "lucide-react";
import { useMemo } from "react";
import { presentPayload } from "../lib/payloadPresentation";
import type {
  BranchBoundaryRule,
  BranchOccurrenceRecord,
  BranchWorkspaceNode,
  ExperimentSession,
} from "../lib/types";
import { Badge } from "./ui/Badge";

type BreakpointState = "Edited" | "Unchanged" | "Skipped";

export type BreakpointDisplayValues =
  | { state: "Edited"; before: unknown; after: unknown }
  | { state: "Unchanged" | "Skipped"; value: unknown };

function formatValue(value: unknown): string {
  if (typeof value === "string") {
    return presentPayload(value, true).text;
  }
  const serialized = JSON.stringify(value);
  return serialized === undefined
    ? String(value)
    : presentPayload(serialized, true).text;
}

export function breakpointDisplayValues(
  rule: BranchBoundaryRule,
  record: BranchOccurrenceRecord | null,
  state: BreakpointState,
): BreakpointDisplayValues {
  if (state === "Edited") {
    return {
      state,
      before: record?.occurrence.currentValue ?? rule.recordedValue,
      after:
        record?.decision?.payload ??
        record?.occurrence.currentValue ??
        rule.recordedValue,
    };
  }
  return {
    state,
    value:
      record?.decision?.payload ??
      record?.occurrence.currentValue ??
      rule.recordedValue,
  };
}

function Value({
  label,
  value,
  tone = "neutral",
}: {
  label: string;
  value: unknown;
  tone?: "neutral" | "edited";
}) {
  return (
    <article className="min-w-0 overflow-hidden rounded border border-border bg-inset p-3">
      <p
        className={`text-[10px] font-semibold uppercase tracking-wider ${
          tone === "edited" ? "text-edited-foreground" : "text-muted-foreground"
        }`}
      >
        {label}
      </p>
      <pre className="mt-2 max-h-80 overflow-auto whitespace-pre-wrap break-words font-mono text-[11px] leading-5 text-fg">
        {formatValue(value)}
      </pre>
    </article>
  );
}

export function BreakpointSummaryList({
  session,
  workspace,
}: {
  session: ExperimentSession;
  workspace: BranchWorkspaceNode | null;
}) {
  const attempt = useMemo(
    () =>
      workspace?.attempts.find(
        (candidate) => candidate.attempt.id === session.latestAttempt?.id,
      ) ??
      workspace?.attempts[0] ??
      null,
    [session.latestAttempt?.id, workspace],
  );

  return (
    <ol className="mt-2 space-y-2">
      {session.branch.boundaryRules
        .filter((rule) => rule.role === "selected")
        .map((rule) => {
          const intervention = session.interventions.find(
            (value) => value.boundaryRuleId === rule.id,
          );
          const skipped = session.skippedBoundaryRuleIds.includes(rule.id);
          const state: BreakpointState = skipped
            ? "Skipped"
            : intervention?.changed
              ? "Edited"
              : "Unchanged";
          const record =
            attempt?.occurrences.find(
              (candidate) => candidate.occurrence.boundaryRuleId === rule.id,
            ) ?? null;
          const display = breakpointDisplayValues(rule, record, state);

          return (
            <li key={rule.id}>
              <details className="group min-w-0 overflow-hidden rounded-md border border-border bg-bg">
                <summary className="flex cursor-pointer list-none items-start justify-between gap-3 p-3 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-ring [&::-webkit-details-marker]:hidden">
                  <div className="min-w-0">
                    <p className="truncate text-xs font-medium text-fg">
                      {rule.operationName} · {rule.boundaryKind}
                    </p>
                    <p className="mt-0.5 font-mono text-[10px] text-muted-foreground">
                      sequence {rule.sequenceIndex}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <Badge
                      tone={
                        state === "Edited"
                          ? "edited"
                          : state === "Skipped"
                            ? "neutral"
                            : "recorded"
                      }
                    >
                      {state}
                    </Badge>
                    <ChevronDown
                      size={15}
                      className="text-muted-foreground transition-transform group-open:rotate-180"
                      aria-hidden
                    />
                  </div>
                </summary>
                <div className="border-t border-border p-3">
                  {!workspace ? (
                    <p role="status" className="text-xs text-muted-foreground">
                      Loading breakpoint content…
                    </p>
                  ) : display.state === "Edited" ? (
                    <div className="grid min-w-0 gap-3 lg:grid-cols-2">
                      <Value label="Before edit" value={display.before} />
                      <Value
                        label="Applied edit"
                        value={display.after}
                        tone="edited"
                      />
                    </div>
                  ) : (
                    <Value
                      label={
                        display.state === "Skipped"
                          ? "Recorded content · breakpoint not reached"
                          : "Content used"
                      }
                      value={display.value}
                    />
                  )}
                </div>
              </details>
            </li>
          );
        })}
    </ol>
  );
}
