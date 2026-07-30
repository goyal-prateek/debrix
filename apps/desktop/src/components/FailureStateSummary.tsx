import type { VisibleStatePresentation } from "../lib/failureStatePresentation";
import { Badge } from "./ui/Badge";

function badgeTone(
  tone: VisibleStatePresentation["tone"],
): "neutral" | "live" | "warning" | "failed" | "verified" {
  switch (tone) {
    case "neutral":
      return "neutral";
    case "info":
      return "live";
    case "warning":
      return "warning";
    case "failure":
      return "failed";
    case "success":
      return "verified";
  }
}

export function FailureStateSummary({
  state,
  headingId,
}: {
  state: VisibleStatePresentation;
  headingId: string;
}) {
  return (
    <section
      aria-labelledby={headingId}
      className="rounded-md border border-border bg-panel px-3 py-2.5"
      data-state-code={state.code}
      role="status"
    >
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="text-sm font-semibold text-fg" id={headingId}>
          {state.label}
        </h2>
        <Badge tone={badgeTone(state.tone)}>{state.code}</Badge>
        {state.blocksFixedProof ? (
          <Badge tone="warning">Blocks Fixed proof</Badge>
        ) : null}
      </div>
      <p className="mt-1 text-xs leading-5 text-muted-foreground">
        {state.explanation}
      </p>
      <p className="mt-1 text-xs text-fg">
        <span className="font-semibold">Next safe action:</span>{" "}
        {state.nextAction}
      </p>
    </section>
  );
}
