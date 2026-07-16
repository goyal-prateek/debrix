import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type SpanRow = {
  spanId: string;
  traceId: string;
  parentSpanId?: string | null;
  name: string;
  debrixKind?: string | null;
  statusCode: number;
  startTimeUnixNano: number;
  endTimeUnixNano: number;
  serviceName?: string | null;
};

function App() {
  const [spans, setSpans] = useState<SpanRow[]>([]);
  const [dbCount, setDbCount] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [rows, count] = await Promise.all([
        invoke<SpanRow[]>("list_recent_spans", { limit: 50 }),
        invoke<number>("db_span_count"),
      ]);
      setSpans(rows);
      setDbCount(count);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  useEffect(() => {
    void refresh();
    const id = window.setInterval(() => void refresh(), 2000);
    return () => window.clearInterval(id);
  }, [refresh]);

  return (
    <main className="flex h-full min-h-full flex-col px-6 py-8">
      <header className="mb-8 flex items-end justify-between gap-4">
        <div>
          <p className="mb-2 text-sm tracking-[0.2em] text-[var(--muted)] uppercase">
            Phase 0 · SQLite ingest
          </p>
          <h1 className="text-4xl font-semibold tracking-tight text-[var(--fg)]">
            Debrix
          </h1>
          <p className="mt-2 text-sm text-[var(--muted)]">
            OTLP/HTTP on :4318 · {dbCount ?? "—"} span(s) in DB
          </p>
        </div>
        <button
          type="button"
          onClick={() => void refresh()}
          className="rounded-md border border-[var(--muted)]/40 px-3 py-1.5 text-sm text-[var(--fg)] hover:border-[var(--accent)]"
        >
          Refresh
        </button>
      </header>

      {error && (
        <p className="mb-4 text-sm text-red-300">{error}</p>
      )}

      <div className="overflow-auto rounded-lg border border-white/10">
        <table className="w-full min-w-[640px] border-collapse text-left text-sm">
          <thead className="bg-white/5 text-[var(--muted)]">
            <tr>
              <th className="px-3 py-2 font-medium">Name</th>
              <th className="px-3 py-2 font-medium">Kind</th>
              <th className="px-3 py-2 font-medium">Service</th>
              <th className="px-3 py-2 font-medium">Trace</th>
              <th className="px-3 py-2 font-medium">Span</th>
            </tr>
          </thead>
          <tbody>
            {spans.length === 0 ? (
              <tr>
                <td colSpan={5} className="px-3 py-8 text-center text-[var(--muted)]">
                  No spans yet. Run{" "}
                  <code className="text-[var(--fg)]">examples/otlp-hello/send_span.py</code>
                </td>
              </tr>
            ) : (
              spans.map((span) => (
                <tr
                  key={span.spanId}
                  className="border-t border-white/5 text-[var(--fg)]"
                >
                  <td className="px-3 py-2 font-medium">{span.name}</td>
                  <td className="px-3 py-2 text-[var(--muted)]">
                    {span.debrixKind ?? "—"}
                  </td>
                  <td className="px-3 py-2 text-[var(--muted)]">
                    {span.serviceName ?? "—"}
                  </td>
                  <td className="px-3 py-2 font-mono text-xs text-[var(--muted)]">
                    {span.traceId.slice(0, 12)}…
                  </td>
                  <td className="px-3 py-2 font-mono text-xs text-[var(--muted)]">
                    {span.spanId.slice(0, 8)}…
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </main>
  );
}

export default App;
