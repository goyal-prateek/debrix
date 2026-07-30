# Private cohort operations and rollback

All production mutations use the protected
**Operate private desktop cohort** GitHub Actions workflow and the
`desktop-production` environment. The publisher token stays in the environment
secret store; it is never copied to a desktop, workflow input, log, issue, or
chat.

## One-mutation workflow

1. Open **Actions → Operate private desktop cohort → Run workflow**.
2. Select exactly one action:
   - `invite`
   - `revoke_account`
   - `set_device_limit`
   - `revoke_installation`
3. Supply only the fields needed by that action.
4. Type `APPLY`.
5. Review and approve the protected `desktop-production` environment job.
6. Confirm the job summary reports **accepted**, a stable state, and its
   idempotency scope.

Inputs are validated before transmission:

- email is required only for invite and is never echoed;
- account and installation identifiers must be canonical UUIDs;
- device limit must be an integer from 1 through 100;
- the production API response is bounded to 64 KiB;
- every call has a unique deterministic idempotency key;
- error summaries contain only a stable code and request ID.

The protected workflow summary is the minimum cohort ledger. Do not create a
second spreadsheet containing raw emails, tokens, OTPs, private links, or
publisher credentials. Account ID, email hash, state, and device limit may
remain in the protected workflow summary.

## Create a one-time invitation link

Use the protected admin portal invitation page for normal cohort access. Choose
an expiry and device limit, create the link, then copy it from the one-time
disclosure. The recipient chooses and verifies their account email; the
operator does not need it in advance.

The link is never recoverable from the list or audit log. If it is lost, revoke
it and create another.

The local fallback reads the publisher credential only from macOS Keychain:

```text
python-engine/scripts/debrix-gate invite create --expires 7d --device-limit 2
python-engine/scripts/debrix-gate invite list
python-engine/scripts/debrix-gate invite revoke <invite-id>
```

Store the protected publisher token under Keychain service
`io.debrix.publisher`, account `desktop-gate`, using Keychain Access. Never pass
it as a command argument or environment variable. `create` prints the complete
URL once; `list` never prints a URL, secret, token, or email.

The existing direct-email `invite` workflow remains an emergency fallback. If
the wrong address is entered through that fallback, revoke the returned account
ID. Do not edit historical audit rows.

## Revoke account

Use `revoke_account` with the account UUID. Revocation invalidates future
session use without deleting local forensic data on the member’s Mac.

Recovery: a revoked account is not automatically reactivated. Use a fresh
invite only after an explicit cohort decision.

## Change device limit

Use `set_device_limit` with the account UUID and the new limit. Lowering the
limit does not select an installation to delete; revoke a specific installation
separately when necessary.

Recovery: rerun with the previous limit using a new workflow run. Never replay a
completed idempotency key with a different request.

## Revoke installation

Use `revoke_installation` with the installation UUID. Other allowed
installations remain unaffected.

Recovery: the operation is intentionally irreversible. The member must
re-authenticate from a permitted installation; increase the account limit only
when the cohort policy allows it.

## Release and configuration rollback

- Bad draft: leave it `DRAFT`; no client policy changes.
- Published bad release: run **Change private desktop release state** with
  `revoke`. Audit history remains.
- Risky feature: publish a new remote config disabling the closed feature name.
- Required-update incident: revoke the release or publish a safe successor;
  preserve update/auth/diagnostics/recovery access.
- Backend outage: the 72-hour policy grace applies. Never alter local evidence
  to work around Gate availability.

## Recovery escalation

An active returning user who consumed or lost the original invitation can use
`https://debrix.io/recover`. Email OTP verification creates a 30-minute,
HttpOnly installer-recovery session. It authorizes only the current private DMG
and an optional two-minute Rust-redeemed desktop handoff. Revoked accounts fail
closed and receive no installer or handoff.

Ask the member for:

- stable support/recovery code;
- bounded request ID, if present;
- signing mode and app version;
- audited diagnostics export.

Never request their database, payload objects, prompt/evidence screenshots,
file paths, token, OTP, raw email, private artifact URL, or GitHub secret.
