import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";
import { CalendarClock, Search, UsersRound } from "lucide-react";
import { type FormEvent } from "react";
import { z } from "zod";

import {
  PageHeading,
  Pagination,
  QueryError,
  StatusBadge,
  TableLoading,
} from "@/components/shared";
import { adminApi } from "@/lib/api";
import {
  WAITLIST_STATUSES,
  WaitlistListSchema,
  type WaitlistList,
  type WaitlistStatus,
  type WaitlistSummary,
} from "@/lib/contracts";

const waitlistSearchSchema = z.object({
  search: z.string().max(200).optional().catch(undefined),
  status: z.enum(WAITLIST_STATUSES).optional().catch(undefined),
  page: z.coerce.number().int().positive().catch(1),
});

export const Route = createFileRoute("/_authenticated/waitlist/")({
  validateSearch: waitlistSearchSchema,
  component: WaitlistPage,
});

function WaitlistPage() {
  const filters = Route.useSearch();
  const navigate = Route.useNavigate();
  const query = new URLSearchParams({
    page: String(filters.page),
    pageSize: "25",
  });
  if (filters.search) query.set("search", filters.search);
  if (filters.status) query.set("status", filters.status);
  const waitlist = useQuery({
    queryKey: ["waitlist", filters],
    queryFn: () =>
      adminApi<WaitlistList>(`/waitlist?${query}`, {
        schema: WaitlistListSchema,
      }),
  });

  function applyFilters(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const search = String(form.get("search") ?? "").trim() || undefined;
    const rawStatus = String(form.get("status") ?? "");
    const status = WAITLIST_STATUSES.includes(rawStatus as WaitlistStatus)
      ? (rawStatus as WaitlistStatus)
      : undefined;
    void navigate({ search: { search, status, page: 1 }, replace: true });
  }

  return (
    <div className="page">
      <PageHeading
        eyebrow="Pipeline"
        title="Waitlist"
        description="Move applicants through demos and onboarding while preserving an attributed history."
        action={
          waitlist.data ? (
            <div className="metric">
              <strong>{waitlist.data.totalItems}</strong>
              <span>matching applicants</span>
            </div>
          ) : null
        }
      />
      <section className="panel table-panel" aria-labelledby="waitlist-records-title">
        <h2 id="waitlist-records-title" className="sr-only">
          Waitlist applicants
        </h2>
        <form className="filter-bar" onSubmit={applyFilters}>
          <label className="search-field">
            <span className="sr-only">Search applicants</span>
            <Search size={16} aria-hidden="true" />
            <input
              name="search"
              type="search"
              defaultValue={filters.search ?? ""}
              placeholder="Search email, project, or framework"
            />
          </label>
          <label>
            <span className="sr-only">Filter by status</span>
            <select name="status" defaultValue={filters.status ?? ""}>
              <option value="">All statuses</option>
              {WAITLIST_STATUSES.map((status) => (
                <option key={status} value={status}>
                  {status.replaceAll("_", " ")}
                </option>
              ))}
            </select>
          </label>
          <button className="button button-secondary" type="submit">
            Apply filters
          </button>
        </form>
        {waitlist.isPending ? <TableLoading label="Loading waitlist" /> : null}
        {waitlist.isError ? (
          <QueryError message={waitlist.error.message} retry={() => waitlist.refetch()} />
        ) : null}
        {waitlist.data ? (
          waitlist.data.data.length ? (
            <>
              <WaitlistTable applicants={waitlist.data.data} filters={filters} />
              <WaitlistCards applicants={waitlist.data.data} filters={filters} />
              <Pagination
                page={waitlist.data.page}
                totalPages={waitlist.data.totalPages}
                onPage={(page) =>
                  navigate({ search: { ...filters, page }, resetScroll: true })
                }
              />
            </>
          ) : (
            <div className="empty-state">
              <UsersRound size={22} aria-hidden="true" />
              <h3>No applicants match</h3>
              <p>Adjust the status or search terms and try again.</p>
            </div>
          )
        ) : null}
      </section>
    </div>
  );
}

function WaitlistTable({
  applicants,
  filters,
}: {
  applicants: WaitlistSummary[];
  filters: z.infer<typeof waitlistSearchSchema>;
}) {
  return (
    <div className="table-scroll waitlist-table">
      <table>
        <thead>
          <tr>
            <th scope="col">Applicant</th>
            <th scope="col">Building</th>
            <th scope="col">Status</th>
            <th scope="col">Demo</th>
            <th scope="col">Applied</th>
            <th scope="col">
              <span className="sr-only">Open</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {applicants.map((applicant) => (
            <tr key={applicant.waitlistId}>
              <td>
                <strong className="table-primary">{applicant.email}</strong>
                <span className="table-secondary">
                  {applicant.frameworks.join(" · ") || "No framework"}
                </span>
              </td>
              <td className="truncate-cell">{applicant.building}</td>
              <td>
                <StatusBadge value={applicant.status} />
              </td>
              <td>{applicant.demoAt ? formatDate(applicant.demoAt) : "Not scheduled"}</td>
              <td>{formatDate(applicant.createdAt)}</td>
              <td className="table-action">
                <Link
                  className="button button-ghost"
                  to="/waitlist/$waitlistId"
                  params={{ waitlistId: applicant.waitlistId }}
                  search={filters}
                >
                  Open
                </Link>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function WaitlistCards({
  applicants,
  filters,
}: {
  applicants: WaitlistSummary[];
  filters: z.infer<typeof waitlistSearchSchema>;
}) {
  return (
    <div className="waitlist-cards">
      {applicants.map((applicant) => (
        <article key={applicant.waitlistId} className="waitlist-card">
          <div className="waitlist-card-heading">
            <div>
              <strong>{applicant.email}</strong>
              <p>{applicant.building}</p>
            </div>
            <StatusBadge value={applicant.status} />
          </div>
          <div className="card-metadata">
            <span>
              <CalendarClock size={15} aria-hidden="true" />
              {applicant.demoAt ? formatDate(applicant.demoAt) : "Demo not scheduled"}
            </span>
            <span>{applicant.frameworks.join(" · ") || "No framework supplied"}</span>
          </div>
          <Link
            className="button button-secondary"
            to="/waitlist/$waitlistId"
            params={{ waitlistId: applicant.waitlistId }}
            search={filters}
          >
            Open applicant
          </Link>
        </article>
      ))}
    </div>
  );
}

function formatDate(value: string) {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
}
