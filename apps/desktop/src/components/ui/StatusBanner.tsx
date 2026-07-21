import type { HTMLAttributes } from "react";
import { cn } from "./cn";

type Tone = "failure" | "warning" | "info" | "success";

const tones: Record<Tone, string> = {
  failure: "border-danger-border bg-danger-bg text-danger-fg",
  warning: "border-warning-border bg-warning-bg text-warning-fg",
  info: "border-info/35 bg-live/10 text-live-foreground",
  success: "border-verify/40 bg-success-bg text-success-fg",
};

export function StatusBanner({
  tone,
  className,
  ...props
}: HTMLAttributes<HTMLDivElement> & { tone: Tone }) {
  return (
    <div
      role={tone === "failure" ? "alert" : "status"}
      className={cn("border px-3 py-2 text-sm", tones[tone], className)}
      {...props}
    />
  );
}
