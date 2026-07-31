import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute, redirect } from "@tanstack/react-router";
import { ShieldCheck, UserCog, UserPlus } from "lucide-react";
import { type FormEvent, useRef, useState } from "react";
import { z } from "zod";

import {
  PageHeading,
  Pagination,
  QueryError,
  StatusBadge,
  TableLoading,
} from "@/components/shared";
import { adminApi, ApiError, createIdempotencyKey } from "@/lib/api";
import {
  AdminPrincipalListSchema,
  AdminPrincipalSchema,
  type AdminPrincipal,
  type AdminPrincipalList,
} from "@/lib/contracts";

const searchSchema = z.object({
  page: z.coerce.number().int().positive().catch(1),
});

export const Route = createFileRoute("/_authenticated/administrators")({
  validateSearch: searchSchema,
  beforeLoad: ({ context }) => {
    if (context.session.accessLevel !== "OWNER") {
      throw redirect({ to: "/invitations", replace: true });
    }
  },
  component: AdministratorsPage,
});

function AdministratorsPage() {
  const search = Route.useSearch();
  const navigate = Route.useNavigate();
  const queryClient = useQueryClient();
  const [inviteError, setInviteError] = useState<string | null>(null);
  const [inviting, setInviting] = useState(false);
  const [revokeTarget, setRevokeTarget] = useState<AdminPrincipal | null>(null);
  const [pendingAction, setPendingAction] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const administrators = useQuery({
    queryKey: ["administrators", search.page],
    queryFn: () =>
      adminApi<AdminPrincipalList>(
        `/admins?page=${search.page}&pageSize=25`,
        { schema: AdminPrincipalListSchema },
      ),
  });

  async function invite(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setInviting(true);
    setInviteError(null);
    const form = event.currentTarget;
    const data = new FormData(form);
    try {
      await adminApi<AdminPrincipal>("/admins/invitations", {
        method: "POST",
        mutation: true,
        idempotencyKey: createIdempotencyKey("admin-invite"),
        schema: AdminPrincipalSchema,
        body: { email: String(data.get("email") ?? "") },
      });
      form.reset();
      await queryClient.invalidateQueries({ queryKey: ["administrators"] });
    } catch (caught) {
      setInviteError(
        caught instanceof ApiError
          ? caught.message
          : "Administrator access could not be invited.",
      );
    } finally {
      setInviting(false);
    }
  }

  async function resend(administrator: AdminPrincipal) {
    setPendingAction(administrator.adminId);
    setActionError(null);
    try {
      await adminApi<AdminPrincipal>(
        `/admins/${encodeURIComponent(administrator.adminId)}/resend`,
        {
          method: "POST",
          mutation: true,
          idempotencyKey: createIdempotencyKey("admin-resend"),
          schema: AdminPrincipalSchema,
        },
      );
      await queryClient.invalidateQueries({ queryKey: ["administrators"] });
    } catch (caught) {
      setActionError(
        caught instanceof ApiError
          ? caught.message
          : "The administrator invitation could not be resent.",
      );
    } finally {
      setPendingAction(null);
    }
  }

  return (
    <div className="page">
      <PageHeading
        eyebrow="Authorization"
        title="Administrators"
        description="Invite and revoke Debrix administrators. Supabase authenticates identity; Mongo controls access."
      />
      <div className="invitations-grid">
        <section className="panel generation-panel" aria-labelledby="invite-admin-title">
          <div className="panel-header">
            <div>
              <h2 id="invite-admin-title">Invite administrator</h2>
              <p>Access activates only after the recipient completes a verified email proof.</p>
            </div>
            <span className="icon-tile" aria-hidden="true">
              <UserPlus size={18} />
            </span>
          </div>
          <form className="inline-form admin-invite-form" onSubmit={invite}>
            <label>
              <span>Email address</span>
              <input
                name="email"
                type="email"
                autoComplete="email"
                maxLength={320}
                required
              />
            </label>
            <button className="button button-primary" type="submit" disabled={inviting}>
              {inviting ? "Inviting…" : "Send invitation"}
            </button>
          </form>
          {inviteError ? (
            <p className="form-error" role="alert">
              {inviteError}
            </p>
          ) : null}
        </section>
        <aside className="security-note">
          <ShieldCheck size={18} aria-hidden="true" />
          <div>
            <strong>Owner controlled</strong>
            <p>
              Only the permanent owner can change administrator access. The owner
              cannot be revoked here.
            </p>
          </div>
        </aside>
      </div>
      <section className="panel table-panel" aria-labelledby="administrators-title">
        <div className="panel-header">
          <div>
            <h2 id="administrators-title">Access roster</h2>
            <p>Every state change is recorded without raw email in the audit trail.</p>
          </div>
        </div>
        {actionError ? (
          <p className="form-error" role="alert">
            {actionError}
          </p>
        ) : null}
        {administrators.isPending ? (
          <TableLoading label="Loading administrators" />
        ) : null}
        {administrators.isError ? (
          <QueryError
            message={administrators.error.message}
            retry={() => administrators.refetch()}
          />
        ) : null}
        {administrators.data ? (
          administrators.data.data.length ? (
            <>
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">Administrator</th>
                      <th scope="col">Access</th>
                      <th scope="col">State</th>
                      <th scope="col">Updated</th>
                      <th scope="col">
                        <span className="sr-only">Actions</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {administrators.data.data.map((administrator) => (
                      <tr key={administrator.adminId}>
                        <td>{administrator.email}</td>
                        <td>{administrator.accessLevel}</td>
                        <td>
                          <StatusBadge value={administrator.state} />
                        </td>
                        <td>{formatDate(administrator.updatedAt)}</td>
                        <td className="table-action administrator-actions">
                          {administrator.state === "INVITED" ? (
                            <button
                              className="button button-ghost"
                              type="button"
                              disabled={pendingAction === administrator.adminId}
                              onClick={() => resend(administrator)}
                            >
                              {pendingAction === administrator.adminId
                                ? "Sending…"
                                : "Resend"}
                            </button>
                          ) : null}
                          {administrator.accessLevel !== "OWNER" &&
                          administrator.state !== "REVOKED" ? (
                            <button
                              className="button button-danger-ghost"
                              type="button"
                              onClick={() => setRevokeTarget(administrator)}
                            >
                              Revoke
                            </button>
                          ) : null}
                          {administrator.accessLevel === "OWNER" ? (
                            <span className="muted-text">Permanent owner</span>
                          ) : null}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <Pagination
                page={administrators.data.page}
                totalPages={administrators.data.totalPages}
                onPage={(page) =>
                  navigate({ search: { page }, replace: false, resetScroll: true })
                }
              />
            </>
          ) : (
            <div className="empty-state">
              <UserCog size={22} aria-hidden="true" />
              <h3>No administrators found</h3>
              <p>Verify the permanent owner migration before inviting anyone.</p>
            </div>
          )
        ) : null}
      </section>
      {revokeTarget ? (
        <RevokeAdministratorDialog
          administrator={revokeTarget}
          onClose={() => setRevokeTarget(null)}
          onRevoked={async () => {
            setRevokeTarget(null);
            await queryClient.invalidateQueries({ queryKey: ["administrators"] });
          }}
        />
      ) : null}
    </div>
  );
}

function RevokeAdministratorDialog({
  administrator,
  onClose,
  onRevoked,
}: {
  administrator: AdminPrincipal;
  onClose: () => void;
  onRevoked: () => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [revoking, setRevoking] = useState(false);

  async function revoke() {
    setRevoking(true);
    setError(null);
    try {
      await adminApi<AdminPrincipal>(
        `/admins/${encodeURIComponent(administrator.adminId)}/revoke`,
        {
          method: "POST",
          mutation: true,
          idempotencyKey: createIdempotencyKey("admin-revoke"),
          schema: AdminPrincipalSchema,
        },
      );
      await onRevoked();
    } catch (caught) {
      setError(
        caught instanceof ApiError
          ? caught.message
          : "Administrator access could not be revoked.",
      );
      setRevoking(false);
    }
  }

  return (
    <dialog
      ref={(node) => {
        dialog.current = node;
        if (node && !node.open) node.showModal();
      }}
      className="confirm-dialog"
      onCancel={onClose}
      onClose={onClose}
    >
      <h2>Revoke administrator?</h2>
      <p>
        Access for {administrator.email} will stop immediately. Their Supabase
        identity will be retained.
      </p>
      {error ? (
        <p className="form-error" role="alert">
          {error}
        </p>
      ) : null}
      <div className="dialog-actions">
        <button className="button button-secondary" type="button" onClick={onClose}>
          Keep access
        </button>
        <button
          className="button button-danger"
          type="button"
          disabled={revoking}
          onClick={revoke}
        >
          {revoking ? "Revoking…" : "Revoke access"}
        </button>
      </div>
    </dialog>
  );
}

function formatDate(value: string) {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
}
