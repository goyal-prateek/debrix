import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { Check, Copy, Link2, ShieldAlert, X } from "lucide-react";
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
import type {
  CreatedInvitation,
  Invitation,
  InvitationList,
} from "@/lib/contracts";
import {
  CreatedInvitationSchema,
  InvitationListSchema,
  InvitationSchema,
} from "@/lib/contracts";

const searchSchema = z.object({
  page: z.coerce.number().int().positive().catch(1),
});

export const Route = createFileRoute("/_authenticated/invitations")({
  validateSearch: searchSchema,
  component: InvitationsPage,
});

function InvitationsPage() {
  const search = Route.useSearch();
  const navigate = Route.useNavigate();
  const queryClient = useQueryClient();
  const [disclosed, setDisclosed] = useState<CreatedInvitation | null>(null);
  const [createError, setCreateError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [revokeTarget, setRevokeTarget] = useState<Invitation | null>(null);

  const invitations = useQuery({
    queryKey: ["invitation-links", search.page],
    queryFn: () =>
      adminApi<InvitationList>(
        `/invitation-links?page=${search.page}&pageSize=25`,
        { schema: InvitationListSchema },
      ),
  });

  async function createInvitation(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setCreating(true);
    setCreateError(null);
    setDisclosed(null);
    const form = new FormData(event.currentTarget);
    try {
      const result = await adminApi<CreatedInvitation>("/invitation-links", {
        method: "POST",
        mutation: true,
        idempotencyKey: createIdempotencyKey("invitation-create"),
        schema: CreatedInvitationSchema,
        body: {
          expiresInDays: Number(form.get("expiresInDays")),
          deviceLimit: Number(form.get("deviceLimit")),
        },
      });
      setDisclosed(result);
      await queryClient.invalidateQueries({ queryKey: ["invitation-links"] });
    } catch (error) {
      setCreateError(
        error instanceof ApiError ? error.message : "The invitation could not be created.",
      );
    } finally {
      setCreating(false);
    }
  }

  return (
    <div className="page">
      <PageHeading
        eyebrow="Cohort access"
        title="Invitation links"
        description="Issue one-time access links without exposing invitation secrets after creation."
      />
      <div className="invitations-grid">
        <section className="panel generation-panel" aria-labelledby="generate-title">
          <div className="panel-header">
            <div>
              <h2 id="generate-title">Generate invitation</h2>
              <p>The full URL is shown once and is never retained in this portal.</p>
            </div>
            <span className="icon-tile" aria-hidden="true">
              <Link2 size={18} />
            </span>
          </div>
          <form className="inline-form" onSubmit={createInvitation}>
            <label>
              <span>Expires after</span>
              <span className="input-suffix">
                <input
                  name="expiresInDays"
                  type="number"
                  min={1}
                  max={30}
                  defaultValue={7}
                  required
                />
                <span>days</span>
              </span>
            </label>
            <label>
              <span>Device limit</span>
              <input
                name="deviceLimit"
                type="number"
                min={1}
                max={100}
                defaultValue={2}
                required
              />
            </label>
            <button className="button button-primary" type="submit" disabled={creating}>
              {creating ? "Generating…" : "Generate link"}
            </button>
          </form>
          {createError ? (
            <p className="form-error" role="alert">
              {createError}
            </p>
          ) : null}
          {disclosed ? (
            <CopyOnceDisclosure invitation={disclosed} onDismiss={() => setDisclosed(null)} />
          ) : null}
        </section>
        <aside className="security-note">
          <ShieldAlert size={18} aria-hidden="true" />
          <div>
            <strong>Bearer capability</strong>
            <p>
              Send the complete link only to its intended recipient. A generated link
              cannot be recovered from this portal.
            </p>
          </div>
        </aside>
      </div>
      <section className="panel table-panel" aria-labelledby="lifecycle-title">
        <div className="panel-header">
          <div>
            <h2 id="lifecycle-title">Lifecycle</h2>
            <p>Newest invitations first. Secret material is excluded.</p>
          </div>
        </div>
        {invitations.isPending ? <TableLoading label="Loading invitation links" /> : null}
        {invitations.isError ? (
          <QueryError message={invitations.error.message} retry={() => invitations.refetch()} />
        ) : null}
        {invitations.data ? (
          invitations.data.data.length ? (
            <>
              <InvitationTable
                invitations={invitations.data.data}
                onRevoke={setRevokeTarget}
              />
              <Pagination
                page={invitations.data.page}
                totalPages={invitations.data.totalPages}
                onPage={(page) =>
                  navigate({ search: { page }, replace: false, resetScroll: true })
                }
              />
            </>
          ) : (
            <div className="empty-state">
              <Link2 size={22} aria-hidden="true" />
              <h3>No invitations yet</h3>
              <p>Generate the first private cohort link above.</p>
            </div>
          )
        ) : null}
      </section>
      {revokeTarget ? (
        <RevokeDialog
          invitation={revokeTarget}
          onClose={() => setRevokeTarget(null)}
          onRevoked={async () => {
            setRevokeTarget(null);
            await queryClient.invalidateQueries({ queryKey: ["invitation-links"] });
          }}
        />
      ) : null}
    </div>
  );
}

function CopyOnceDisclosure({
  invitation,
  onDismiss,
}: {
  invitation: CreatedInvitation;
  onDismiss: () => void;
}) {
  const [copied, setCopied] = useState(false);
  async function copy() {
    await navigator.clipboard.writeText(invitation.invitationUrl);
    setCopied(true);
  }
  return (
    <div className="copy-disclosure" role="status">
      <div className="copy-disclosure-heading">
        <div>
          <strong>Copy this link now</strong>
          <p>It will disappear when you dismiss this message or leave the page.</p>
        </div>
        <button className="icon-button" type="button" aria-label="Dismiss link" onClick={onDismiss}>
          <X size={16} aria-hidden="true" />
        </button>
      </div>
      <code>{invitation.invitationUrl}</code>
      <button className="button button-secondary" type="button" onClick={copy}>
        {copied ? <Check size={16} aria-hidden="true" /> : <Copy size={16} aria-hidden="true" />}
        {copied ? "Copied" : "Copy invitation"}
      </button>
    </div>
  );
}

function InvitationTable({
  invitations,
  onRevoke,
}: {
  invitations: Invitation[];
  onRevoke: (invitation: Invitation) => void;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th scope="col">Created</th>
            <th scope="col">State</th>
            <th scope="col">Expires</th>
            <th scope="col">Devices</th>
            <th scope="col">Created by</th>
            <th scope="col">
              <span className="sr-only">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {invitations.map((invitation) => (
            <tr key={invitation.inviteId}>
              <td>{formatDate(invitation.createdAt)}</td>
              <td>
                <StatusBadge value={invitation.state} />
              </td>
              <td>{formatDate(invitation.expiresAt)}</td>
              <td>{invitation.deviceLimit}</td>
              <td>{invitation.createdBy}</td>
              <td className="table-action">
                {invitation.state === "ACTIVE" ? (
                  <button
                    className="button button-danger-ghost"
                    type="button"
                    onClick={() => onRevoke(invitation)}
                  >
                    Revoke
                  </button>
                ) : (
                  <span className="muted-text">—</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function RevokeDialog({
  invitation,
  onClose,
  onRevoked,
}: {
  invitation: Invitation;
  onClose: () => void;
  onRevoked: () => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [revoking, setRevoking] = useState(false);

  async function revoke() {
    setRevoking(true);
    try {
      await adminApi<Invitation>(
        `/invitation-links/${encodeURIComponent(invitation.inviteId)}/revoke`,
        {
          method: "POST",
          mutation: true,
          idempotencyKey: createIdempotencyKey("invitation-revoke"),
          schema: InvitationSchema,
        },
      );
      await onRevoked();
    } catch (caught) {
      setError(caught instanceof ApiError ? caught.message : "The invitation could not be revoked.");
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
      <h2>Revoke invitation?</h2>
      <p>
        The recipient will no longer be able to use this link. This action cannot be
        undone.
      </p>
      {error ? <p className="form-error">{error}</p> : null}
      <div className="dialog-actions">
        <button className="button button-secondary" type="button" onClick={onClose}>
          Keep active
        </button>
        <button className="button button-danger" type="button" disabled={revoking} onClick={revoke}>
          {revoking ? "Revoking…" : "Revoke invitation"}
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
