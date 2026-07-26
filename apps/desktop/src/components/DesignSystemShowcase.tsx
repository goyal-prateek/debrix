import { Activity, Search } from "lucide-react";
import { useState } from "react";
import {
  BRANCH_DRAFT_FIXTURE,
  BRANCH_GRAPH_FIXTURE,
  BRANCH_INSPECTOR_GRAPH_FIXTURE,
  BRANCH_INSPECTOR_WORKSPACE_FIXTURE,
  BRANCH_COMPARISON_FIXTURE,
  BRANCH_LLM_FIXTURE,
  BRANCH_PREVIEW_FIXTURE,
  BRANCH_WAITING_FIXTURE,
} from "../lib/branchFixtures";
import { ORIGINAL_LINEAGE_ID, type LineageId } from "../lib/branchLineage";
import {
  EMPTY_NARRATIVE_FIXTURE,
  FIXED_NARRATIVE_FIXTURE,
  RECURRENCE_NARRATIVE_FIXTURE,
  STALE_NARRATIVE_FIXTURE,
} from "../lib/failureNarrativeFixtures";
import { useMediaQuery } from "../lib/useMediaQuery";
import { ThemeToggle } from "../theme/ThemeToggle";
import { BranchLineageTree } from "./BranchLineageTree";
import { BranchCreateDialog } from "./BranchCreateDialog";
import { BranchInspector } from "./BranchInspector";
import { BreakpointWorkspace } from "./BreakpointWorkspace";
import { FailureNarrative } from "./FailureNarrative";
import { Button } from "./ui/Button";
import { ProvenanceBadge, SemanticStatusBadge } from "./ui/SemanticBadge";
import { StatusBanner } from "./ui/StatusBanner";

export function DesignSystemShowcase() {
  const [selectedBranch, setSelectedBranch] =
    useState<LineageId>(ORIGINAL_LINEAGE_ID);
  const compactBranchFixture = useMediaQuery("(max-width: 980px)");
  const [branchDialogOpen, setBranchDialogOpen] = useState(false);
  const [comparisonAvailability, setComparisonAvailability] = useState<
    "ready" | "pending" | "unavailable"
  >("ready");
  const [branchDialogTrigger, setBranchDialogTrigger] =
    useState<HTMLButtonElement | null>(null);
  const [narrativeState, setNarrativeState] = useState<
    "fixed" | "stale" | "recurrence" | "empty" | "loading" | "error"
  >("fixed");
  const narrativeModel =
    narrativeState === "stale"
      ? STALE_NARRATIVE_FIXTURE
      : narrativeState === "recurrence"
        ? RECURRENCE_NARRATIVE_FIXTURE
        : narrativeState === "empty"
          ? EMPTY_NARRATIVE_FIXTURE
          : FIXED_NARRATIVE_FIXTURE;

  return (
    <main className="h-full overflow-auto bg-background text-foreground">
      <div className="mx-auto max-w-5xl px-6 py-8">
        <header className="flex items-start justify-between gap-4 border-b border-border pb-6">
          <div>
            <p className="text-[10px] font-medium uppercase tracking-[0.16em] text-muted-foreground">
              Fixture-backed review
            </p>
            <h1 className="mt-1 font-display text-3xl font-semibold tracking-tight">
              Debrix design system
            </h1>
            <p className="mt-2 max-w-2xl text-sm text-muted-foreground">
              Theme, status, provenance, controls, and forensic evidence without
              a running Tauri service.
            </p>
          </div>
          <div className="w-44">
            <ThemeToggle showLabel />
          </div>
        </header>

        <section className="grid gap-5 py-6 lg:grid-cols-2">
          <div className="rounded-lg border border-border bg-card p-5 shadow-low">
            <h2 className="font-display text-lg font-semibold">Results</h2>
            <div className="mt-4 flex flex-wrap gap-2">
              <SemanticStatusBadge status="failed" />
              <SemanticStatusBadge status="diagnostic-pass" />
              <SemanticStatusBadge status="inconclusive" />
              <SemanticStatusBadge status="verified" />
            </div>
          </div>

          <div className="rounded-lg border border-border bg-card p-5 shadow-low">
            <h2 className="font-display text-lg font-semibold">Provenance</h2>
            <div className="mt-4 flex flex-wrap gap-2">
              <ProvenanceBadge provenance="recorded" />
              <ProvenanceBadge provenance="edited" />
              <ProvenanceBadge provenance="live" />
            </div>
          </div>

          <div className="rounded-lg border border-border bg-card p-5 shadow-low">
            <h2 className="font-display text-lg font-semibold">Controls</h2>
            <div className="mt-4 flex flex-wrap gap-2">
              <Button variant="primary">Run replay</Button>
              <Button>Compare evidence</Button>
              <Button variant="ghost">Dismiss</Button>
              <Button variant="danger">Delete capture</Button>
            </div>
            <label className="mt-4 block text-xs font-medium text-muted-foreground">
              Search traces
              <span className="mt-1.5 flex h-9 items-center gap-2 rounded-md border border-input bg-control px-2.5 text-foreground focus-within:border-ring">
                <Search size={15} strokeWidth={1.75} aria-hidden />
                <input
                  defaultValue="status = error"
                  className="min-w-0 flex-1 bg-transparent font-mono text-xs outline-none"
                />
              </span>
            </label>
          </div>

          <div className="rounded-lg border border-border bg-card p-5 shadow-low">
            <h2 className="font-display text-lg font-semibold">States</h2>
            <div className="mt-4 space-y-2">
              <StatusBanner tone="failure">
                Failed · tool returned an empty result.
              </StatusBanner>
              <StatusBanner tone="warning">
                Diagnostic pass · not a verified fix.
              </StatusBanner>
              <StatusBanner tone="info">
                Live · replay is executing.
              </StatusBanner>
              <StatusBanner tone="success">
                Verified · no-override rerun passed.
              </StatusBanner>
            </div>
          </div>
        </section>

        <section className="rounded-lg border border-border bg-card shadow-medium">
          <div className="flex items-center justify-between border-b border-border px-4 py-3">
            <div>
              <p className="font-mono text-[10px] uppercase tracking-[0.12em] text-muted-foreground">
                Evidence fixture
              </p>
              <h2 className="mt-1 text-sm font-semibold">search_destination</h2>
            </div>
            <SemanticStatusBadge status="failed" />
          </div>
          <div className="grid md:grid-cols-[14rem_minmax(0,1fr)]">
            <aside className="border-b border-border bg-panel p-3 md:border-r md:border-b-0">
              <button className="flex w-full items-center gap-2 rounded-md border border-border bg-accent px-2.5 py-2 text-left text-xs text-accent-foreground">
                <Activity size={15} strokeWidth={1.75} />
                Original run
              </button>
            </aside>
            <pre className="overflow-auto p-4 font-mono text-xs leading-relaxed text-foreground">
              <code>{`tool.call({ country: "France" })\n→ []\n\nassert destinations.length > 0\n→ Failed`}</code>
            </pre>
          </div>
        </section>

        <section className="mt-6 space-y-4">
          <div>
            <p className="text-[10px] font-medium uppercase tracking-[0.16em] text-muted-foreground">
              FW v3 fixture
            </p>
            <h2 className="mt-1 font-display text-xl font-semibold">
              Verification narrative
            </h2>
            <p className="mt-1 max-w-3xl text-sm text-muted-foreground">
              Diagnostic lineage, independently recorded production change,
              user-owned no-override run, immutable proof, and regression
              recurrence using the production narrative component.
            </p>
          </div>
          <div
            className="flex flex-wrap gap-2"
            aria-label="Verification narrative fixture states"
          >
            {(
              [
                "fixed",
                "stale",
                "recurrence",
                "empty",
                "loading",
                "error",
              ] as const
            ).map((value) => (
              <Button
                key={value}
                size="sm"
                variant={narrativeState === value ? "primary" : "ghost"}
                aria-pressed={narrativeState === value}
                onClick={() => setNarrativeState(value)}
              >
                {value.replace(/^./, (letter) => letter.toUpperCase())}
              </Button>
            ))}
          </div>
          <FailureNarrative
            model={narrativeModel}
            loading={narrativeState === "loading"}
            verificationError={
              narrativeState === "error"
                ? "The pinned verification definition could not be read safely."
                : null
            }
            branchLoading={false}
            branchError={null}
            onRetryVerification={() => setNarrativeState("fixed")}
            onRetryBranches={() => undefined}
            onOpenBranches={() => undefined}
            onJumpTo={() => undefined}
          />
        </section>

        <section className="mt-6 space-y-4">
          <div>
            <p className="text-[10px] font-medium uppercase tracking-[0.16em] text-muted-foreground">
              FW v2 fixture
            </p>
            <h2 className="mt-1 font-display text-xl font-semibold">
              Breakpoint and nested lineage
            </h2>
            <p className="mt-1 text-sm text-muted-foreground">
              Original, sibling experiments, nested child, and a persistent
              paused state using the production components.
            </p>
            <Button
              className="mt-3"
              onClick={(event) => {
                setBranchDialogTrigger(event.currentTarget);
                setBranchDialogOpen(true);
              }}
            >
              Preview Branch from here
            </Button>
          </div>
          <BreakpointWorkspace
            view={BRANCH_WAITING_FIXTURE}
            onChanged={async () => undefined}
          />
          <div className="h-[34rem]">
            <BranchLineageTree
              graph={BRANCH_GRAPH_FIXTURE}
              selectedId={selectedBranch}
              activeBranchId={
                BRANCH_WAITING_FIXTURE.activeAttempt?.branchId ?? null
              }
              compact={compactBranchFixture}
              onSelect={setSelectedBranch}
            />
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Comparison fixture
            </span>
            {(["ready", "pending", "unavailable"] as const).map((value) => (
              <Button
                key={value}
                size="sm"
                variant={comparisonAvailability === value ? "primary" : "ghost"}
                onClick={() => setComparisonAvailability(value)}
              >
                {value}
              </Button>
            ))}
          </div>
          <div className="h-[40rem]">
            <BranchInspector
              detail={{
                snapshot: {
                  summary: {
                    id: "failure_snapshot_fixture_original",
                    sourceTraceId: "0".repeat(32),
                    schemaVersion: 1,
                    capturedAt: "2026-07-26T00:00:00.000Z",
                    completeness: "complete",
                    partialReasons: [],
                    digestSha256: "c".repeat(64),
                    spanCount: 8,
                    attributeCount: 24,
                    eventCount: 2,
                    payloadCount: 4,
                  },
                },
              }}
              graph={BRANCH_INSPECTOR_GRAPH_FIXTURE}
              selectedId={BRANCH_LLM_FIXTURE.id}
              workspace={BRANCH_INSPECTOR_WORKSPACE_FIXTURE}
              loading={false}
              hasActiveAttempt={false}
              onBranchFrom={() => undefined}
              onArm={async () => undefined}
              onOpenTrace={() => undefined}
              onChanged={async () => undefined}
              comparisonFixture={
                comparisonAvailability === "ready"
                  ? BRANCH_COMPARISON_FIXTURE
                  : {
                      ...BRANCH_COMPARISON_FIXTURE,
                      availability: comparisonAvailability,
                      unavailableReason:
                        comparisonAvailability === "pending"
                          ? "The latest branch attempt is still running."
                          : "The latest branch attempt ended without a result snapshot.",
                      baseline: null,
                      result: null,
                      path: [],
                      firstDivergence: null,
                      baselineHasError: null,
                      resultHasError: null,
                      canonicalDigest: null,
                    }
              }
            />
          </div>
          <BranchCreateDialog
            open={branchDialogOpen}
            failureId={BRANCH_GRAPH_FIXTURE.failureId}
            parentBranchId={null}
            baselineLabel="Original evidence"
            returnFocusElement={branchDialogTrigger}
            previewOverride={BRANCH_PREVIEW_FIXTURE}
            createOverride={async () => BRANCH_DRAFT_FIXTURE}
            onClose={() => setBranchDialogOpen(false)}
            onCreated={async () => setSelectedBranch(BRANCH_DRAFT_FIXTURE.id)}
          />
        </section>
      </div>
    </main>
  );
}
