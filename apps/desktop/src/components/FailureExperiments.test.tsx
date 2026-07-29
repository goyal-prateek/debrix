import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FailureDetail } from "../lib/types";
import {
  FailureExperiments,
  preferredExperimentSession,
} from "./FailureExperiments";

const detail = {
  failure: {
    id: "failure_01arz3ndektsv4rrffq69g5fav",
    displayNumber: 7,
    title: "Destination result is empty",
    status: "investigating",
    ownerLabel: null,
    version: 1,
    createdAt: "2026-07-26T00:00:00.000Z",
    updatedAt: "2026-07-26T00:00:00.000Z",
    lastActivityAt: "2026-07-26T00:00:00.000Z",
    outcomeContractState: "not_defined",
  },
  snapshot: {
    summary: {
      id: "snapshot_original",
      sourceTraceId: "0".repeat(32),
      schemaVersion: 1,
      capturedAt: "2026-07-26T00:00:00.000Z",
      completeness: "complete",
      partialReasons: [],
      digestSha256: "a".repeat(64),
      spanCount: 0,
      attributeCount: 0,
      eventCount: 0,
      payloadCount: 0,
    },
    trace: {
      traceId: "0".repeat(32),
      serviceName: null,
      agentName: null,
      startedAtNs: null,
      endedAtNs: null,
      reportedSpanCount: 0,
      hasOtelError: true,
      manualFailed: false,
    },
    spans: [],
    payloadPins: [],
  },
  traceLinks: [],
  notes: [],
  hypotheses: [],
  experimentPlans: [],
  reproductions: [],
  activity: [],
} as FailureDetail;

function renderExperiments(initialSection: "baseline" | "setup") {
  return renderToStaticMarkup(
    <FailureExperiments
      detail={detail}
      initialSection={initialSection}
      activeReplay={null}
      onReplayStateChanged={async () => undefined}
      onOpenTrace={() => undefined}
      onOpenFailure={() => undefined}
      onOpenVerification={() => undefined}
      onReload={async () => detail}
    />,
  );
}

function buttonTag(html: string, id: string): string {
  const tag = html.match(new RegExp(`<button[^>]*id="${id}"[^>]*>`))?.[0];
  expect(tag).toBeDefined();
  return tag ?? "";
}

describe("FailureExperiments", () => {
  it("keeps cancelled sessions in history when a saved result exists", () => {
    const selected = preferredExperimentSession([
      { status: "cancelled" },
      { status: "promoted" },
    ]);

    expect(selected?.status).toBe("promoted");
  });

  it("keeps an active session ahead of saved history", () => {
    const selected = preferredExperimentSession([
      { status: "promoted" },
      { status: "paused" },
    ]);

    expect(selected?.status).toBe("paused");
  });

  it("keeps baseline history secondary while it is open", () => {
    const html = renderExperiments("baseline");
    const baseline = buttonTag(html, "experiment-mode-baseline");
    const change = buttonTag(html, "experiment-mode-change");

    expect(baseline).toContain('aria-expanded="true"');
    expect(baseline).toContain('data-state="open"');
    expect(html).toContain("Baseline runs");
    expect(change).toContain('aria-expanded="false"');
    expect(change).toContain('data-state="closed"');
    expect(html).toContain("New experiment");
    expect(html).toContain('id="unchanged-runs-panel"');
  });

  it("opens the compact new-experiment setup", () => {
    const html = renderExperiments("setup");
    const baseline = buttonTag(html, "experiment-mode-baseline");
    const change = buttonTag(html, "experiment-mode-change");

    expect(baseline).toContain('aria-expanded="false"');
    expect(baseline).toContain('data-state="closed"');
    expect(change).toContain('aria-expanded="true"');
    expect(change).toContain('data-state="open"');
    expect(html).toContain('id="experiment-setup-panel"');
    expect(html).toContain("What do you expect?");
    expect(html).toContain("Start experiment");
    expect(html).not.toContain("Create experiment");
    expect(html).not.toContain("Arm and run");
  });

  it("constrains setup tracks so long breakpoint JSON cannot widen the workspace", () => {
    const html = renderExperiments("setup");

    expect(html).toContain(
      "grid-cols-[repeat(auto-fit,minmax(min(100%,20rem),1fr))]",
    );
    expect(html).toContain('<fieldset class="min-w-0">');
    expect(html).toContain(
      'id="experiment-setup-panel" class="min-w-0 rounded-lg',
    );
  });
});
