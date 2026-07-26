import { ChevronDown } from "lucide-react";
import { activitySummary } from "../lib/failureNotebook";
import type { FailureActivityRevision } from "../lib/types";

type Props = {
  activity: FailureActivityRevision[];
  showHeading?: boolean;
};

function formatted(value: unknown | null): string {
  return value == null ? "null" : JSON.stringify(value, null, 2);
}

function absoluteTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.valueOf()) ? value : date.toLocaleString();
}

export function FailureActivity({ activity, showHeading = true }: Props) {
  const ordered = [...activity].sort(
    (left, right) => right.sequence - left.sequence,
  );
  return (
    <section
      aria-labelledby={showHeading ? "failure-activity-heading" : undefined}
      aria-label={showHeading ? undefined : "Activity history"}
    >
      {showHeading ? (
        <div className="mb-3">
          <h2
            id="failure-activity-heading"
            className="text-sm font-semibold text-fg"
          >
            Activity
          </h2>
          <p className="mt-1 text-xs text-muted-foreground">
            Complete, append-only investigation provenance.
          </p>
        </div>
      ) : null}
      {ordered.length ? (
        <ol className="space-y-2">
          {ordered.map((entry) => (
            <li key={entry.id}>
              <details className="group border border-border bg-panel">
                <summary className="flex cursor-pointer list-none items-start gap-2 px-3 py-2.5">
                  <ChevronDown
                    size={14}
                    aria-hidden
                    className="mt-0.5 shrink-0 transition-transform group-open:rotate-180"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="block text-xs font-medium text-fg">
                      {activitySummary(entry)}
                    </span>
                    <span className="mt-1 block text-[11px] leading-5 text-muted-foreground">
                      {entry.actor.label} ({entry.actor.kind.replace(/_/g, " ")}
                      ){" · "}
                      {absoluteTime(entry.occurredAt)}
                    </span>
                    <span className="block truncate font-mono text-[10px] text-muted-foreground">
                      #{entry.sequence} · {entry.subjectType} ·{" "}
                      {entry.subjectId}
                    </span>
                  </span>
                </summary>
                <div className="grid gap-3 border-t border-border px-3 py-3 xl:grid-cols-2">
                  <div className="min-w-0">
                    <p className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
                      Before
                    </p>
                    <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words bg-bg p-2 font-mono text-[11px] leading-5 text-fg">
                      {formatted(entry.before)}
                    </pre>
                  </div>
                  <div className="min-w-0">
                    <p className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
                      After
                    </p>
                    <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words bg-bg p-2 font-mono text-[11px] leading-5 text-fg">
                      {formatted(entry.after)}
                    </pre>
                  </div>
                </div>
              </details>
            </li>
          ))}
        </ol>
      ) : (
        <p className="text-xs text-muted-foreground">
          No investigation activity yet.
        </p>
      )}
    </section>
  );
}
