import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { ArrowLeft, CalendarClock, MessageSquareText, X } from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  useEffect,
  useRef,
  useState,
} from "react";
import { z } from "zod";

import { QueryError, StatusBadge, TableLoading } from "@/components/shared";
import { adminApi, ApiError, createIdempotencyKey } from "@/lib/api";
import {
  WAITLIST_STATUSES,
  WaitlistActivitySchema,
  WaitlistDetailSchema,
  type WaitlistActivity,
  type WaitlistDetail,
  type WaitlistStatus,
} from "@/lib/contracts";

const detailSearchSchema = z.object({
  search: z.string().max(200).optional().catch(undefined),
  status: z.enum(WAITLIST_STATUSES).optional().catch(undefined),
  page: z.coerce.number().int().positive().catch(1),
});

export const Route = createFileRoute("/_authenticated/waitlist/$waitlistId")({
  validateSearch: detailSearchSchema,
  component: WaitlistDetailPage,
});

function WaitlistDetailPage() {
  const { waitlistId } = Route.useParams();
  const filters = Route.useSearch();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const sheetRef = useRef<HTMLElement>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [noteError, setNoteError] = useState<string | null>(null);

  useEffect(() => {
    sheetRef.current?.focus();
  }, []);

  const detail = useQuery({
    queryKey: ["waitlist-detail", waitlistId],
    queryFn: () =>
      adminApi<WaitlistDetail>(`/waitlist/${encodeURIComponent(waitlistId)}`, {
        schema: WaitlistDetailSchema,
      }),
  });

  const update = useMutation({
    mutationFn: (body: {
      adminVersion: number;
      status: WaitlistStatus;
      demoAt: string | null;
    }) =>
      adminApi<WaitlistDetail>(`/waitlist/${encodeURIComponent(waitlistId)}`, {
        method: "PATCH",
        mutation: true,
        idempotencyKey: createIdempotencyKey("waitlist-update"),
        schema: WaitlistDetailSchema,
        body,
      }),
    onSuccess: async (data) => {
      setUpdateError(null);
      queryClient.setQueryData(["waitlist-detail", waitlistId], data);
      await queryClient.invalidateQueries({ queryKey: ["waitlist"] });
    },
    onError: async (error) => {
      setUpdateError(
        error instanceof ApiError ? error.message : "The applicant could not be updated.",
      );
      if (error instanceof ApiError && error.status === 409) {
        await detail.refetch();
      }
    },
  });

  const addNote = useMutation({
    mutationFn: ({ note, key }: { note: string; key: string }) =>
      adminApi<WaitlistActivity>(
        `/waitlist/${encodeURIComponent(waitlistId)}/notes`,
        {
          method: "POST",
          mutation: true,
          idempotencyKey: key,
          schema: WaitlistActivitySchema,
          body: { note },
        },
      ),
    onSuccess: async () => {
      setNoteError(null);
      await detail.refetch();
    },
    onError: (error) =>
      setNoteError(
        error instanceof ApiError ? error.message : "The note could not be saved.",
      ),
  });

  function savePipeline(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!detail.data) return;
    const form = new FormData(event.currentTarget);
    const status = String(form.get("status")) as WaitlistStatus;
    const localDemoAt = String(form.get("demoAt") ?? "");
    update.mutate({
      adminVersion: detail.data.adminVersion,
      status,
      demoAt: localDemoAt ? new Date(localDemoAt).toISOString() : null,
    });
  }

  function saveNote(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    const note = String(data.get("note") ?? "").trim();
    if (!note) return;
    addNote.mutate(
      { note, key: createIdempotencyKey("waitlist-note") },
      { onSuccess: () => form.reset() },
    );
  }

  function handleSheetKeyDown(event: KeyboardEvent<HTMLElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      void navigate({ to: "/waitlist", search: filters });
      return;
    }
    if (event.key !== "Tab") return;
    const focusable = Array.from(
      event.currentTarget.querySelectorAll<HTMLElement>(
        'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((element) => !element.hasAttribute("hidden"));
    if (!focusable.length) {
      event.preventDefault();
      return;
    }
    const first = focusable[0];
    const last = focusable.at(-1);
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last?.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  return (
    <div className="detail-route">
      <Link
        className="detail-scrim"
        to="/waitlist"
        search={filters}
        aria-label="Close applicant details"
      />
      <aside
        ref={sheetRef}
        className="detail-sheet"
        role="dialog"
        aria-modal="true"
        aria-labelledby="applicant-title"
        tabIndex={-1}
        onKeyDown={handleSheetKeyDown}
      >
        <header className="detail-header">
          <Link
            className="icon-button detail-back"
            to="/waitlist"
            search={filters}
            aria-label="Back to waitlist"
          >
            <ArrowLeft size={18} aria-hidden="true" />
          </Link>
          <div>
            <p className="eyebrow">Applicant detail</p>
            <h1 id="applicant-title">{detail.data?.email ?? "Loading applicant…"}</h1>
          </div>
          <Link
            className="icon-button detail-close"
            to="/waitlist"
            search={filters}
            aria-label="Close applicant details"
          >
            <X size={18} aria-hidden="true" />
          </Link>
        </header>
        <div className="detail-content">
          {detail.isPending ? <TableLoading label="Loading applicant detail" /> : null}
          {detail.isError ? (
            <QueryError message={detail.error.message} retry={() => detail.refetch()} />
          ) : null}
          {detail.data ? (
            <>
              <ApplicantSummary applicant={detail.data} />
              <section className="detail-section" aria-labelledby="pipeline-title">
                <div className="section-heading">
                  <div>
                    <h2 id="pipeline-title">Pipeline</h2>
                    <p>Version {detail.data.adminVersion}</p>
                  </div>
                  <StatusBadge value={detail.data.status} />
                </div>
                <form className="stack-form compact-form" onSubmit={savePipeline}>
                  <label>
                    <span>Status</span>
                    <select name="status" defaultValue={detail.data.status}>
                      {WAITLIST_STATUSES.map((status) => (
                        <option key={status} value={status}>
                          {status.replaceAll("_", " ")}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    <span>Demo time</span>
                    <input
                      key={detail.data.demoAt}
                      name="demoAt"
                      type="datetime-local"
                      defaultValue={toLocalInput(detail.data.demoAt)}
                    />
                  </label>
                  {updateError ? (
                    <p className="form-error" role="alert">
                      {updateError}
                    </p>
                  ) : null}
                  <button
                    className="button button-primary"
                    type="submit"
                    disabled={update.isPending}
                  >
                    {update.isPending ? "Saving…" : "Save pipeline"}
                  </button>
                </form>
              </section>
              <section className="detail-section" aria-labelledby="notes-title">
                <div className="section-heading">
                  <div>
                    <h2 id="notes-title">Add note</h2>
                    <p>Plain text · attributed · append-only</p>
                  </div>
                  <MessageSquareText size={18} aria-hidden="true" />
                </div>
                <form className="stack-form compact-form" onSubmit={saveNote}>
                  <label>
                    <span className="sr-only">Note</span>
                    <textarea
                      name="note"
                      rows={4}
                      minLength={1}
                      maxLength={4000}
                      placeholder="Record context, decisions, or next steps…"
                      required
                    />
                  </label>
                  {noteError ? (
                    <p className="form-error" role="alert">
                      {noteError}
                    </p>
                  ) : null}
                  <button
                    className="button button-secondary"
                    type="submit"
                    disabled={addNote.isPending}
                  >
                    {addNote.isPending ? "Adding…" : "Add note"}
                  </button>
                </form>
              </section>
              <Timeline activity={detail.data.timeline} />
            </>
          ) : null}
        </div>
      </aside>
    </div>
  );
}

function ApplicantSummary({ applicant }: { applicant: WaitlistDetail }) {
  return (
    <section className="detail-section applicant-summary" aria-labelledby="context-title">
      <div className="section-heading">
        <div>
          <h2 id="context-title">Applicant context</h2>
          <p>Submitted {formatDate(applicant.createdAt)}</p>
        </div>
      </div>
      <dl className="detail-list">
        <div>
          <dt>Building</dt>
          <dd>{applicant.building}</dd>
        </div>
        <div>
          <dt>Frameworks</dt>
          <dd>
            {[...applicant.frameworks, applicant.frameworkOther]
              .filter(Boolean)
              .join(" · ") || "Not supplied"}
          </dd>
        </div>
        <div>
          <dt>Debugging pain</dt>
          <dd>{applicant.debuggingPain}</dd>
        </div>
        <div>
          <dt>Interview</dt>
          <dd>{applicant.designPartnerInterview ? "Open to interview" : "Not requested"}</dd>
        </div>
        <div>
          <dt>Source</dt>
          <dd>{applicant.source}</dd>
        </div>
      </dl>
    </section>
  );
}

function Timeline({ activity }: { activity: WaitlistActivity[] }) {
  return (
    <section className="detail-section" aria-labelledby="timeline-title">
      <div className="section-heading">
        <div>
          <h2 id="timeline-title">Activity</h2>
          <p>Newest first</p>
        </div>
      </div>
      {activity.length ? (
        <ol className="timeline">
          {activity.map((item) => (
            <li key={item.activityId}>
              <span className="timeline-marker" aria-hidden="true" />
              <div>
                <div className="timeline-heading">
                  <strong>{activityTitle(item)}</strong>
                  <time dateTime={item.createdAt}>{formatDate(item.createdAt)}</time>
                </div>
                {item.note ? <p className="note-body">{item.note}</p> : null}
                {item.kind === "ADMIN_UPDATE" ? (
                  <p>
                    {item.fromStatus} → {item.toStatus}
                    {item.toDemoAt !== item.fromDemoAt
                      ? ` · Demo ${item.toDemoAt ? formatDate(item.toDemoAt) : "cleared"}`
                      : ""}
                  </p>
                ) : null}
                <span className="timeline-actor">{item.actorEmail}</span>
              </div>
            </li>
          ))}
        </ol>
      ) : (
        <div className="empty-state compact-empty">
          <CalendarClock size={20} aria-hidden="true" />
          <h3>No admin activity</h3>
          <p>This legacy record has not been changed.</p>
        </div>
      )}
    </section>
  );
}

function activityTitle(item: WaitlistActivity) {
  return item.kind === "NOTE" ? "Note added" : "Pipeline updated";
}

function formatDate(value: string) {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
}

function toLocalInput(value: string | null) {
  if (!value) return "";
  const date = new Date(value);
  const offset = date.getTimezoneOffset() * 60_000;
  return new Date(date.getTime() - offset).toISOString().slice(0, 16);
}
