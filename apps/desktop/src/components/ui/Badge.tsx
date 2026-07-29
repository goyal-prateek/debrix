import type { HTMLAttributes } from "react";
import { cn } from "./cn";

type BadgeTone =
  | "neutral"
  | "recorded"
  | "edited"
  | "live"
  | "failed"
  | "warning"
  | "verified";

const tones: Record<BadgeTone, string> = {
  neutral: "border-border bg-muted text-muted-foreground",
  recorded: "border-border bg-recorded text-recorded-foreground",
  edited: "border-warning-border bg-edited text-edited-foreground",
  live: "border-live/40 bg-live/10 text-live-foreground",
  failed: "border-danger-border bg-danger-bg text-danger-fg",
  warning: "border-warning-border bg-warning-bg text-warning-fg",
  verified: "border-verify/40 bg-success-bg text-success-fg",
};

export function Badge({
  className,
  tone = "neutral",
  ...props
}: HTMLAttributes<HTMLSpanElement> & { tone?: BadgeTone }) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full border px-2 py-0.5 text-[11px] font-medium",
        tones[tone],
        className,
      )}
      {...props}
    />
  );
}
