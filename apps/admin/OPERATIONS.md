# Debrix Admin Operations

This runbook covers the private Gate cohort only. Keep operator credentials,
invitation URLs, account identifiers, and support material in the protected
systems named below. Never copy them into this repository, GitHub issue bodies,
Notion, analytics, Sentry, or chat.

## Minimum cohort ledger

The operational ledger is the combination of these server-owned records:

| Purpose | Protected source | Permitted fields |
| --- | --- | --- |
| Applicant follow-up | MongoDB waitlist and append-only activity | applicant email, submitted product context, pipeline status, nullable demo time, version, attributed notes |
| Invitation lifecycle | MongoDB `gate_*` collections | invitation UUID, state, device limit, expiry, creation/claim/revocation timestamps, operator attribution |
| Cohort access | MongoDB `gate_*` collections | account UUID, normalized-email hash, state, device limit |
| Installed devices | MongoDB `gate_*` collections | random installation UUID, account UUID, app/OS versions, coarse country, state, last-seen time |
| Operator sessions | MongoDB `gate_*` collections | Supabase identity UUID, email hash, opaque session-token hash, expiry, state |
| Administrator authorization | MongoDB | Supabase identity UUID, protected normalized email and hash, role, access level, state, version, lifecycle timestamps |

Invitation bearer URLs are shown only in the successful creation response.
Do not add the URL or secret to the ledger. The portal does not expose signup
IP addresses or user-agent strings. Admin and desktop login IP addresses are
retained only for throttling and are cleared after 30 days; coarse regions are
cleared after 90 days.

## Administrator authentication and recovery

The portal supports password, email-code, one-click email-link, and
administrator-invitation proof sign-in. Supabase authenticates identity only.
All methods revalidate the Supabase subject and normalized email against the
Mongo `admin_principals` record before issuing the eight-hour Debrix session.
Supabase metadata and JWT roles are ignored.
Supabase access and refresh credentials must never be copied from the
confirmation URL, browser, logs, or developer tools.

For routine password recovery:

1. Open `https://admin.debrix.io/forgot-password`.
2. Request one email containing both a six-digit code and a recovery link.
3. Either verify the code or explicitly continue from the link.
4. Set a 12–128 character password. Spaces are permitted.
5. Confirm automatic navigation to Invitations, then verify the previous
   Debrix admin session is rejected in any other browser.

Recovery codes, links, and capabilities expire after ten minutes and are
single-use. A completed reset atomically consumes the recovery capability,
revokes every older Debrix admin session for that Supabase identity, and issues
one fresh session. Replayed links and consumed recovery cookies must fail.

For an emergency reset, first confirm the operator is `ACTIVE` in Mongo and is
not banned in Supabase. Use Supabase’s protected **send recovery**
operation so the configured Debrix recovery template and
`https://admin.debrix.io/auth/confirm` callback are preserved. Do not generate
or paste a recovery link into chat or a support case, and do not change the
password directly in Supabase unless the Gate backend is restored and all
older Debrix sessions are separately revoked. If email delivery is unavailable,
stop and restore the configured SMTP path; do not bypass Mongo authorization.

## Administrator access lifecycle

Only the permanent owner uses **Administrators** in the portal:

1. Invite the normalized administrator email. A new identity receives the
   branded Supabase Invite-user email; an existing identity receives the
   sign-in OTP/magic-link email.
2. Confirm the principal remains `INVITED` until the first valid proof.
3. Use **Resend** only for an `INVITED` principal.
4. Use **Revoke** to change Mongo first and invalidate every active Debrix
   session and recovery capability. The Supabase identity remains intact.

Ordinary administrators must not see the navigation item and receive `403`
from owner APIs. The permanent owner cannot be revoked or demoted through HTTP.
Owner transfer uses the separate audited maintenance command, never the portal.
If Mongo or Supabase is unavailable, stop and restore the dependency; do not
recreate roles in Supabase as a routine workaround.

For emergency old-code rollback after provider-role removal, run the protected
`restore-supabase-role` maintenance action. It reconstructs only active Mongo
principals and must be followed by roll-forward plus
`remove-supabase-role`. Never edit provider role metadata by hand.

Audit investigation uses only action, identity UUID when known, normalized
email hash, stable reason code, request/IP rate metadata, and timestamp. Never
add raw email, code, password, URL, token hash supplied by a user, provider
credential, or recovery capability to an audit record.

## Production deployment

1. Apply `infra/admin-portal.yml` in `us-east-1` with the issued Debrix wildcard
   ACM certificate, the existing GitHub OIDC provider ARN, and the exact
   immutable `admin-production` GitHub subject.
2. Create `admin.debrix.io` in the existing Cloudflare zone as a CNAME to the
   stack's `AdminDnsTarget`. Do not create a paid Route 53 hosted zone.
3. Create the protected GitHub environment `admin-production` with deployment
   approval, prevent administrators from bypassing protection, and limit tags
   to `admin-v*`.
4. Set only these environment variables:
   `ADMIN_AWS_REGION`, `ADMIN_AWS_ROLE_ARN`, `ADMIN_S3_BUCKET`, and
   `ADMIN_CLOUDFRONT_DISTRIBUTION_ID`. The workflow uses OIDC and requires no
   static AWS access-key secret.
5. Tag an exact reviewed commit as `admin-vX.Y.Z`. The workflow rebuilds and
   validates that immutable tag, archives the build under its release prefix,
   updates the live prefix, and invalidates only non-cacheable documents.

The private bucket, versioning, encryption, block-public-access policy, OAC,
release prefix, and CloudFront invalidation are verified by the workflow.

## Transactional email branding

Supabase Magic-link/OTP, Reset-password, and Invite-user mail plus the Resend
`waitlist-confirmation` template follow the reviewed contract under
`apps/admin/email-templates/`. The shared Debrix mark is published at:

`https://admin.debrix.io/assets/email/debrix-icon-v1.png`

The icon is intentionally stored in the existing private admin bucket and
served through the existing CloudFront OAC distribution. Do not make the bucket
public or introduce a second asset distribution. The admin release contract
pins the 128 px PNG digest.

Before changing a provider template, verify the asset URL returns `image/png`
with one-year immutable caching. Never overwrite `v1`; publish a new versioned
object, test the provider draft, send a test delivery, and only then publish the
template. Roll back through the provider's template version history. Do not
delete an older icon while any historical or queued email may reference it.

## Portal rollback

Use the **Deploy admin release to S3 + CloudFront** workflow with
`workflow_dispatch` and select a previously accepted `admin-v*` tag. The
workflow rebuilds the tag, verifies it byte-for-byte against its immutable S3
release package, deploys it to the live prefix, and waits for document
invalidation. Do not move or recreate an existing release tag.

If the portal itself is unavailable, use the protected GitHub cohort workflows
or the publisher CLI as the emergency operations surface while rollback runs.

## Desktop release and feature rollback

- Revoke a bad desktop release with **Change desktop release state** using the
  release UUID and action `revoke`. Revocation preserves its audit history and
  removes it from future policy.
- Disable a compromised feature with **Create desktop Gate config** and the
  smallest necessary closed feature-enum list. Confirm production bootstrap
  returns the new immutable config version.
- Never publish a replacement release or broad feature-disable config as an
  unreviewed test. Draft records do not affect clients.

## Account and installation response

Use **Operate private desktop cohort**:

- `revoke_account` for suspected account compromise or cohort removal;
- `revoke_installation` for one lost or untrusted Mac;
- `set_device_limit` for an explicit account exception;
- `invite` only as the direct-email emergency fallback.

Record the workflow request ID and stable result code in the protected support
case. Do not paste access/refresh tokens, invitation links, private artifact
URLs, or raw audit metadata.

## Privacy-safe support intake

Ask the user to open the desktop Support Center and provide only:

- stable support code and request ID;
- app version, release channel, and signing mode;
- stable Gate/auth/update/recovery code;
- policy age category and database integrity state;
- whether retry, backup verification, or restart succeeded.

Do not request prompts, trace/span content, tool arguments/results, payloads,
database files, exported evidence, tokens, email addresses, commands, SQL,
URLs, or local paths. If engineering needs a diagnostic export, use the
Rust-owned sanitized export and verify its boundary before attaching it to the
protected support case.

## Recovery escalation

1. Keep the desktop in recovery-only mode; do not create a new workspace.
2. Preserve the failed source, WAL/SHM sidecars, payload root, and verified
   backup generations.
3. Run **Verify backup** and record only its stable result code.
4. If verification passes, use the explicit restore action. The failed source
   must move to quarantine and the app must restart before normal use.
5. If verification or restore fails, stop. Retain both source and backup,
   collect the sanitized support export, and escalate using the stable code.

Backend, authentication, signing, or policy outages must never trigger local
evidence deletion, orphan sweeping, or an empty-workspace fallback.

## Gate persistence recovery

MongoDB is the only Debrix persistence dependency for Gate and the admin
portal. Supabase remains the authentication provider, and private S3 remains
the release-artifact provider. There is no SQL migration, Postgres fallback,
dual write, or legacy read path.

If Mongo is unavailable, expect Gate and protected admin routes to return a
retryable degradation while unrelated non-Mongo routes remain available.
Restore the configured Mongo replica set and restart the backend; do not
recreate sessions, invitations, accounts, or release metadata manually.
Supabase identities and S3 artifacts are outside a Gate-state reset.

## Gate retention operations

Mongo TTL cleanup is asynchronous. The backend always checks functional
expiry before authorizing a session, proof, recovery, invitation, probe, or
handoff; the presence of an expired document never extends access.

| Data | Retention |
| --- | --- |
| Provider proofs, admin recovery capabilities, invitation browser sessions, desktop probes, and both handoff types | Functional expiry |
| Installer recoveries | Later of code or recovery-session expiry |
| Desktop sessions and refresh history | Refresh-session expiry plus 30 days |
| Admin sessions | Eight-hour expiry plus 30 days |
| Idempotency records | 7 days |
| Login and invitation-rate events | 90 days; full IP removed after 30 days |
| Admin authentication events | 180 days; full IP removed after 30 days |
| Invitation links and claims | Invitation expiry plus 180 days |
| Sanitized Gate audits | 365 days |
| Accounts, installations, releases, channels, and remote configurations | No automatic deletion |
| Admin principals and principal events | Retained indefinitely |

At backend startup, verify that every expected TTL index uses
`expireAfterSeconds: 0`. The backend idempotently backfills missing
`delete_at` values from existing BSON dates, logs malformed source timestamps
without modifying those documents, runs privacy scrubbing immediately, and
repeats maintenance every 24 hours. A maintenance failure is retried and must
not disable unrelated routes.

Before a retention deployment, record production collection counts,
`storageSize`, `totalIndexSize`, and index names without exporting document
contents. After deployment, confirm active admin/desktop sessions and active
invitations remain usable, then verify an expired test capability is rejected
immediately and disappears after the TTL monitor runs. Restart the backend and
repeat health, bootstrap, owner sign-in, session-persistence, publisher, and
invitation create/revoke acceptance. Investigate any nonzero malformed
backfill count; never repair or delete those records blindly.

Keep the `gate_*` prefix. Mongo has a flat collection namespace, so the prefix
is the Gate domain boundary and avoids future collisions with generic names
such as `sessions`, `accounts`, and `audits`. Do not consolidate collections or
split Gate into another database solely to reduce collection count: neither
changes storage cost on the current cluster, while both add index, backup,
access-control, and transaction complexity.
