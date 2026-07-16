import { formatDurationNs } from "../lib/time";
import { STATUS_ERROR, type SpanDetail as SpanDetailData } from "../lib/types";

type Props = {
  detail: SpanDetailData | null;
  loading: boolean;
};

const PRETTY_KEYS = new Set(["debrix.messages", "debrix.response"]);

function prettyValue(key: string, value: string): string {
  if (!PRETTY_KEYS.has(key)) return value;
  try {
    return JSON.stringify(JSON.parse(value), null, 2);
  } catch {
    return value;
  }
}

function statusLabel(code: number): string {
  if (code === STATUS_ERROR) return "ERROR";
  if (code === 1) return "OK";
  return "UNSET";
}

export function SpanDetail({ detail, loading }: Props) {
  if (loading) {
    return (
      <div className="px-4 py-6 text-sm text-[var(--muted)]">Loading…</div>
    );
  }

  if (!detail) {
    return (
      <div className="px-4 py-6 text-sm text-[var(--muted)]">
        Click a span in the waterfall to inspect attributes, messages, and
        errors.
      </div>
    );
  }

  const { span, attributes, events } = detail;
  const duration = span.endTimeUnixNano - span.startTimeUnixNano;
  const errorSummary = attributes.find((a) => a.key === "debrix.error.summary");
  const messages = attributes.find((a) => a.key === "debrix.messages");
  const response = attributes.find((a) => a.key === "debrix.response");
  const otherAttrs = attributes.filter(
    (a) =>
      a.key !== "debrix.error.summary" &&
      a.key !== "debrix.messages" &&
      a.key !== "debrix.response",
  );

  return (
    <div className="flex h-full min-h-0 flex-col overflow-auto px-4 py-3">
      <header className="mb-4 border-b border-white/10 pb-3">
        <p className="text-[10px] uppercase tracking-wider text-[var(--muted)]">
          {span.debrixKind ?? "span"}
        </p>
        <h2 className="mt-1 text-lg font-medium text-[var(--fg)]">{span.name}</h2>
        <div className="mt-2 flex flex-wrap gap-3 text-xs text-[var(--muted)]">
          <span
            className={
              span.statusCode === STATUS_ERROR
                ? "text-red-300"
                : "text-emerald-300/80"
            }
          >
            {statusLabel(span.statusCode)}
          </span>
          <span>{formatDurationNs(duration)}</span>
          <span className="font-mono">{span.spanId.slice(0, 12)}…</span>
        </div>
        {span.statusMessage ? (
          <p className="mt-2 text-sm text-red-200/90">{span.statusMessage}</p>
        ) : null}
        {errorSummary ? (
          <p className="mt-2 text-sm text-red-200">{errorSummary.value}</p>
        ) : null}
      </header>

      {messages ? (
        <section className="mb-4">
          <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
            Messages
          </h3>
          <pre className="overflow-auto rounded bg-black/30 p-3 font-mono text-xs text-[var(--fg)] whitespace-pre-wrap">
            {prettyValue(messages.key, messages.value)}
          </pre>
        </section>
      ) : null}

      {response ? (
        <section className="mb-4">
          <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
            Response
          </h3>
          <pre className="overflow-auto rounded bg-black/30 p-3 font-mono text-xs text-[var(--fg)] whitespace-pre-wrap">
            {prettyValue(response.key, response.value)}
          </pre>
        </section>
      ) : null}

      <section className="mb-4">
        <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
          Attributes
        </h3>
        {otherAttrs.length === 0 ? (
          <p className="text-sm text-[var(--muted)]">None</p>
        ) : (
          <dl className="space-y-2">
            {otherAttrs.map((a) => (
              <div key={a.key}>
                <dt className="font-mono text-[11px] text-[var(--muted)]">
                  {a.key}
                </dt>
                <dd className="mt-0.5 break-all font-mono text-xs text-[var(--fg)]">
                  {a.value}
                </dd>
              </div>
            ))}
          </dl>
        )}
      </section>

      <section>
        <h3 className="mb-2 text-[10px] uppercase tracking-wider text-[var(--muted)]">
          Events
        </h3>
        {events.length === 0 ? (
          <p className="text-sm text-[var(--muted)]">None</p>
        ) : (
          <ul className="space-y-2">
            {events.map((ev, i) => (
              <li
                key={`${ev.name}-${ev.timeUnixNano}-${i}`}
                className="rounded bg-black/20 px-2 py-1.5"
              >
                <div className="text-sm text-[var(--fg)]">{ev.name}</div>
                {ev.attributesJson ? (
                  <pre className="mt-1 overflow-auto font-mono text-[11px] text-[var(--muted)] whitespace-pre-wrap">
                    {(() => {
                      try {
                        return JSON.stringify(
                          JSON.parse(ev.attributesJson),
                          null,
                          2,
                        );
                      } catch {
                        return ev.attributesJson;
                      }
                    })()}
                  </pre>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
