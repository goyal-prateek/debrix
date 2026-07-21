import { Activity, Search } from "lucide-react";
import { ThemeToggle } from "../theme/ThemeToggle";
import { Button } from "./ui/Button";
import {
  ProvenanceBadge,
  SemanticStatusBadge,
} from "./ui/SemanticBadge";
import { StatusBanner } from "./ui/StatusBanner";

export function DesignSystemShowcase() {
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
              <StatusBanner tone="failure">Failed · tool returned an empty result.</StatusBanner>
              <StatusBanner tone="warning">Diagnostic pass · not a verified fix.</StatusBanner>
              <StatusBanner tone="info">Live · replay is executing.</StatusBanner>
              <StatusBanner tone="success">Verified · no-override rerun passed.</StatusBanner>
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
            <pre className="overflow-auto p-4 font-mono text-xs leading-relaxed text-foreground"><code>{`tool.call({ country: "France" })\n→ []\n\nassert destinations.length > 0\n→ Failed`}</code></pre>
          </div>
        </section>
      </div>
    </main>
  );
}
