# Private Invitation and Desktop Handoff Plan

## Summary

Replace manual email allowlisting as the normal private-cohort workflow with a
single-use invitation URL. The recipient will complete a focused two-step web
flow:

1. Download, install, and open Debrix.
2. Verify an email address and hand the authenticated session to Debrix.

The existing direct-email invitation endpoint remains available as an emergency
operator fallback.

The invitation URL is a bearer capability. Opening or downloading from it does
not consume it. A link is consumed only after successful email OTP verification
and account creation.

## Locked decisions

- Target: macOS on Apple Silicon.
- Public page: `https://debrix.io/invite`.
- The invitation secret is carried in the URL fragment:

  ```text
  https://debrix.io/invite#<high-entropy-secret>
  ```

- The secret is exchanged through a POST body, removed from the visible URL,
  never stored in `localStorage`, and stored only as a cryptographic hash on the
  server.
- One invitation creates at most one account.
- Default invitation lifetime: seven days, configurable by the operator.
- OTP lifetime: ten minutes.
- Desktop probe and authentication handoff lifetime: two minutes.
- Subsequent login remains email plus OTP. Password login is not included.
- Supabase remains a server-only, replaceable identity provider.
- Resend remains the authentication-email delivery provider.
- Private DMGs remain in S3 and are exposed only through short-lived presigned
  download URLs.
- The browser never receives a Supabase session, Debrix access token, refresh
  token, publisher credential, S3 credential, or permanent artifact URL.
- No PostHog, Sentry, advertising, session replay, or third-party scripts run on
  the invitation page.

## Invalid invitation behavior

The invitation page must fail closed.

Visiting any of these forms without a usable invitation secret:

```text
https://debrix.io/invite
https://debrix.io/invite#
https://debrix.io/invite#<malformed-or-unknown-secret>
```

must render a dedicated invalid state:

> This isn't a valid invite.
>
> Check that you opened the complete private invitation link. If you still
> cannot continue, ask the person who invited you for a new link.

Requirements:

- Use the machine state `INVALID_INVITATION`.
- Do not show the email field, OTP field, download button, release metadata,
  checksum, app-detection controls, or authentication actions.
- Do not create an invitation session.
- Do not issue a presigned S3 URL.
- Do not reveal whether a similarly formatted invitation ever existed.
- Offer only:
  - `Return to debrix.io`;
  - `Contact support`.
- Use the same response and user-facing state for missing, malformed, and
  unknown secrets.
- Expired, claimed, and revoked invitations receive their own safe states
  after a valid secret has been resolved.
- The route must be `noindex`, `no-store`, and use
  `Referrer-Policy: no-referrer`.

## User journey

```mermaid
flowchart TD
    A["Operator generates one-time invitation"] --> B["Recipient opens private page"]
    B --> C{"Invitation secret present and valid?"}
    C -->|"No"| D["Show: This isn't a valid invite"]
    C -->|"Yes"| E["Create short-lived browser invitation session"]
    E --> F["Step 1: Download and install Debrix"]
    F --> G["User chooses Open Debrix"]
    G --> H{"Debrix acknowledges probe?"}
    H -->|"Yes"| I["Complete Step 1 automatically"]
    H -->|"Blocked or unavailable"| J["User chooses I've installed Debrix—continue"]
    I --> K["Step 2: Enter email"]
    J --> K
    K --> L["Send six-digit OTP"]
    L --> M["Verify OTP"]
    M --> N["Create account and consume invitation atomically"]
    N --> O["Issue one-time desktop handoff"]
    O --> P["Open Debrix with debrix:// handoff"]
    P --> Q["Rust redeems handoff"]
    Q --> R["Store Debrix session in macOS Keychain"]
    R --> S["Open authenticated desktop UI"]
```

## Invitation lifecycle

### States

```text
AVAILABLE -> RESERVED -> CLAIMED
     |            |
     |            +-> AVAILABLE when an unverified reservation expires
     +-> EXPIRED
     +-> REVOKED
```

### Rules

- A page view never consumes an invitation.
- A security scanner or link preview must not consume an invitation.
- Downloading a DMG never consumes an invitation.
- Sending an OTP creates a temporary reservation bound to an email hash.
- The user may correct the email by invalidating the active challenge.
- Limit an invitation to three distinct email corrections.
- Only successful OTP verification and account creation move it to `CLAIMED`.
- The claim transaction must lock the invitation row and permit only one
  winner under concurrent verification.
- If desktop handoff fails after the claim, the verified user can sign in to
  Debrix with the normal email and OTP flow.
- Claimed, expired, and revoked links cannot register another address.

## Web invitation session

On initial page load:

1. Read the secret from the fragment in memory.
2. If it is missing or malformed, render `INVALID_INVITATION` locally without
   calling a download or authentication endpoint.
3. POST the secret to the Gate API.
4. Resolve it using a constant-time hash comparison or indexed secure digest.
5. Replace the URL with `https://debrix.io/invite` using
   `history.replaceState`.
6. Set a scoped invitation-session cookie:
   - `HttpOnly`;
   - `Secure`;
   - `SameSite=Strict`;
   - short-lived;
   - restricted to invitation endpoints.
7. Return only sanitized invitation and current published release metadata.

The production CORS configuration must allow credentials only from the exact
`https://debrix.io` origin.

## Page structure

Use a focused onboarding layout instead of the normal marketing navigation:

```text
Debrix · Private early access

[1 Download & install] ------ [2 Verify your email]

+--------------------------------------------------+
| Current step                                     |
|                                                  |
| Instructions or form                             |
|                                                  |
| Primary action                                   |
| Secondary and recovery actions                   |
+--------------------------------------------------+

Privacy notice · Support
```

Design requirements:

- Reuse the existing Debrix design-system tokens, typography, spacing, buttons,
  inputs, status banners, and Lucide icon style.
- Do not introduce a separate invitation-page palette.
- Use semantic HTML and an ordered-list progress indicator.
- Mark the active step with `aria-current="step"`.
- Never communicate state through color alone.
- Use visible `:focus-visible` rings.
- Maintain at least 44 by 44 pixel interactive targets.
- Use `aria-live` for app-detection, OTP, and handoff status changes.
- Respect `prefers-reduced-motion`.
- Validate at 375, 768, 1024, and 1440 pixel widths.

## Step 1: Download and install

### Release information

Show:

- Debrix for macOS;
- Apple Silicon requirement;
- current published Gate release version;
- file size;
- SHA-256 checksum with a copy action;
- signing mode;
- clear ad-hoc or Developer ID installation instructions.

### Actions

- Primary: `Download Debrix`.
- After download, primary: `Open Debrix`.
- Secondary: `I've installed Debrix—continue`.
- Tertiary: `Download again`.

The download endpoint authorizes the browser invitation session and creates a
five-minute presigned URL for the published Gate DMG. It must not reveal the S3
bucket, permanent artifact key, updater archive, or publisher metadata.

For ad-hoc builds, show:

1. Open the DMG.
2. Drag Debrix into Applications.
3. Try opening Debrix once.
4. Open **System Settings -> Privacy & Security**.
5. Choose **Open Anyway** and confirm.

Never instruct users to disable Gatekeeper globally or remove quarantine
attributes globally.

## Desktop detection and acknowledgement

A browser cannot reliably query whether an arbitrary native macOS application
is installed. Detection therefore uses three layers:

1. Page visibility and timing as a non-authoritative UX hint.
2. A short-lived `debrix://` probe.
3. A server acknowledgement from Debrix as the authoritative signal.

### Probe sequence

1. The page creates a short-lived probe through the Gate API.
2. The user clicks `Open Debrix`.
3. The page starts:
   - a timeout;
   - `visibilitychange`, `pagehide`, and `blur` listeners;
   - polling for probe acknowledgement.
4. The browser attempts:

   ```text
   debrix://invite/probe#<one-time-probe-code>
   ```

5. Debrix validates the route and exchanges the probe code through Rust.
6. The Gate API records the acknowledgement without storing the raw code.
7. The page observes the acknowledgement, announces success, marks Step 1
   complete, and advances to Step 2.

Visibility changes alone must never complete the step or affect security state.
They may only change the message to `Debrix may have opened...`.

If no acknowledgement arrives, show:

> Debrix didn't open automatically.

with `Try opening Debrix again`, `Download again`, and
`I've installed Debrix—continue`.

## Step 2: Email and OTP

### Email entry

Show:

- a persistent `Email address` label;
- an email input with browser autocomplete;
- `Send verification code`;
- an explanation that the invitation will be permanently bound to the verified
  address;
- privacy and support links;
- a way to return to installation instructions.

On submission:

- normalize the email on the server;
- rate-limit by invitation, IP, and email hash;
- reserve the invitation for the challenge lifetime;
- return an enumeration-safe response;
- send the OTP through the existing authentication mail boundary.

### OTP verification

Use one accessible six-digit field:

- `inputmode="numeric"`;
- `autocomplete="one-time-code"`;
- paste support;
- clear inline validation;
- disabled duplicate submission while verifying.

Actions:

- `Verify and open Debrix`;
- `Use a different email`;
- `Resend code` after a countdown.

Never use six unrelated single-character inputs.

### Successful claim

OTP verification must atomically:

1. lock and validate the invitation;
2. verify its reservation and expiry;
3. create or activate the identity-provider subject;
4. create the Debrix account;
5. apply the invitation's device limit;
6. mark the invitation `CLAIMED`;
7. append sanitized audit events;
8. issue a short-lived, single-use desktop handoff.

## Browser-to-desktop handoff

After claim, attempt:

```text
debrix://auth/handoff#<one-time-handoff-code>
```

The page must also show:

- `Open Debrix`;
- `Copy handoff code`;
- a short explanation of where to paste the code in Debrix;
- a retry action if the handoff expires.

The handoff code:

- is random and high entropy;
- is stored only as a hash;
- expires after two minutes;
- is single-use;
- may be bound to the installation that acknowledged the Step 1 probe;
- is exchanged only by Rust;
- never contains an account ID, email, Supabase token, or Debrix session.

Rust exchanges the code using:

```http
POST /www/desktop-gate/v1/auth/handoffs/redeem
```

with the code in the request body, receives the Debrix access and refresh
credentials, and stores them in macOS Keychain. The webview receives only
sanitized authenticated session state.

## Data model

### `gate.invitation_links`

- `id`;
- `token_hash`;
- `state`;
- `expires_at`;
- `device_limit`;
- `created_by`;
- `created_at`;
- `reserved_at`;
- `claimed_at`;
- `claimed_account_id`;
- `revoked_at`.

### `gate.invitation_claims`

- `id`;
- `invitation_id`;
- `email_hash`;
- `identity_subject`;
- `state`;
- `attempt_count`;
- `email_change_count`;
- `expires_at`;
- `verified_at`;
- `created_at`.

### `gate.desktop_probes`

- `id`;
- `code_hash`;
- `invitation_id`;
- optional `installation_id`;
- `expires_at`;
- `acknowledged_at`;
- `created_at`.

### `gate.auth_handoffs`

- `id`;
- `code_hash`;
- `account_id`;
- `invitation_id`;
- optional `installation_id`;
- `expires_at`;
- `redeemed_at`;
- `created_at`.

Existing account, installation, session, release, remote-config, and audit tables
remain authoritative.

## API surface

### Publisher-only

```http
POST /www/desktop-gate/v1/admin/invitation-links
GET  /www/desktop-gate/v1/admin/invitation-links
POST /www/desktop-gate/v1/admin/invitation-links/{inviteId}/revoke
```

Creation returns the complete URL exactly once. Listing never returns the
secret or reconstructs the URL.

### Browser invitation flow

```http
POST /www/desktop-gate/v1/invitations/session
GET  /www/desktop-gate/v1/invitations/current
POST /www/desktop-gate/v1/invitations/download
POST /www/desktop-gate/v1/invitations/probes
GET  /www/desktop-gate/v1/invitations/probes/{probeId}
POST /www/desktop-gate/v1/invitations/claims
POST /www/desktop-gate/v1/invitations/claims/{claimId}/verify
POST /www/desktop-gate/v1/invitations/claims/{claimId}/resend
```

### Desktop handoff

```http
POST /www/desktop-gate/v1/auth/handoffs/redeem
```

All mutations require idempotency keys. All failures use the existing Gate
error envelope with stable machine codes.

## Operator workflow

Provide a safe local operator command:

```text
debrix-gate invite create --expires 7d --device-limit 2
debrix-gate invite list
debrix-gate invite revoke <invite-id>
```

Requirements:

- Read the publisher credential from an encrypted local store.
- Never place it in a command argument, shell history, process listing, log, or
  generated file.
- Print or copy the complete invitation URL only at creation.
- Never print the raw token again.
- Listing shows ID, state, expiry, device limit, and timestamps only.

## Failure and recovery states

The page requires explicit presentations for:

- `INVALID_INVITATION`;
- `EXPIRED_INVITATION`;
- `CLAIMED_INVITATION`;
- `REVOKED_INVITATION`;
- unsupported Intel Mac;
- download unavailable;
- Debrix acknowledgement unavailable;
- OTP delayed;
- OTP invalid or expired;
- too many attempts;
- another claim in progress;
- email verified but automatic app opening blocked;
- handoff expired;
- account revoked.

Every failure must offer one safe next action: retry, resend, open manually,
copy the handoff code, request a new invitation, return to Debrix, or contact
support.

## Returning-user recovery

A consumed invitation is not reusable for reinstalling the application.

Add a separate returning-user recovery flow:

1. Visit a private installer recovery page.
2. Enter the active account email.
3. Verify an OTP.
4. Receive a short-lived current DMG URL.
5. Optionally receive a new desktop handoff.

Revoked accounts cannot use this recovery path.

## Audit and privacy invariants

Audit:

- invitation created;
- invitation revoked;
- download issued;
- probe acknowledged;
- claim started;
- OTP accepted or rejected;
- invitation claimed;
- handoff redeemed or rejected.

Never log or audit:

- raw email;
- invitation token;
- invitation URL;
- OTP;
- probe code;
- handoff code;
- presigned S3 URL;
- access or refresh token;
- prompts, evidence, payloads, database contents, or filesystem paths.

Use invitation IDs, account IDs where authorized, email hashes, stable actions,
stable error codes, sanitized metadata, and request IDs.

## Executable implementation phases

### Phase 1: Contracts and threat model

- Freeze state machines, API fixtures, expiry values, error codes, redaction
  rules, and page copy.
- Add valid, missing-secret, malformed, expired, claimed, revoked, and additive
  response fixtures.

Exit:

- Missing or invalid secrets always produce `INVALID_INVITATION`.
- No unresolved invitation-consumption or recovery decisions remain.

### Phase 2: Invitation capability and operator controls

- Add forward-only migrations.
- Implement hashed invitation storage.
- Add publisher create, list, and revoke endpoints.
- Add safe operator commands.
- Preserve the direct-email invitation endpoint.

Exit:

- Lifecycle, expiry, revocation, replay, idempotency, and concurrency tests pass.

### Phase 3: Step 1 and private download

- Add the Astro invitation route and invalid-state page.
- Add invitation-session exchange and scoped cookie.
- Add published-release metadata and private DMG download.
- Add Step 1 installation guidance.

Exit:

- A valid link can download only the current published Gate DMG.
- A URL without a secret shows `This isn't a valid invite`.

### Phase 4: App acknowledgement

- Extend the typed deep-link parser with `invite/probe`.
- Add Rust-owned probe exchange.
- Add browser timing and visibility hints.
- Add authoritative acknowledgement polling and manual continuation.

Exit:

- Installed/opened, blocked, absent, delayed, and manually continued paths work
  in Safari and Chrome.

### Phase 5: Email OTP claim

- Add invitation reservation and claim records.
- Integrate the existing Supabase/Resend authentication boundary.
- Add OTP entry, resend, email correction, abuse limits, and atomic claiming.

Exit:

- One invitation activates exactly one verified email under concurrent use.

### Phase 6: Desktop handoff

- Add one-time handoff issuance and redemption.
- Add strict deep-link parsing for `auth/handoff`.
- Exchange through Rust and persist sessions only in Keychain.
- Add automatic-open and copy/paste fallback UI.

Exit:

- The web flow opens an authenticated desktop session without exposing session
  credentials to the browser or webview.

### Phase 7: Recovery and production rehearsal

- Add every explicit failure state.
- Add returning-user installer recovery.
- Add operator documentation and cohort support instructions.
- Rehearse the flow with a controlled production invitation.

Exit:

- Production tests pass for valid, invalid, missing, expired, revoked, replayed,
  concurrent, interrupted, provider-outage, and reinstall scenarios.

## Verification matrix

- A bare `/invite` URL cannot download or authenticate.
- A malformed or unknown fragment receives the same invalid state.
- A link scanner cannot consume or reserve an invitation.
- Two concurrent claim attempts create only one account.
- Replayed invitation, OTP, probe, and handoff values fail.
- Partial database failures do not consume the invitation.
- Provider failures leave local evidence and invitation state safe.
- Private artifacts remain inaccessible without a valid invitation or account.
- Presigned URLs expire and are never logged.
- Invalid or oversized deep links are rejected.
- Browser URL, history, console, network logs, audit events, and application logs
  contain no protected values.
- Keyboard-only and screen-reader journeys work.
- Reduced motion is honored.
- Layout works at all supported widths.
- Ad-hoc installation instructions match current macOS behavior.
- Developer ID releases remove the manual Gatekeeper instructions
  automatically.
- Account and installation revocation block login, download, updates, and
  handoff redemption.

## Definition of done

The founder can generate one private link without knowing the recipient's email.
The recipient can use that link to install Debrix, verify an email, and open an
authenticated desktop session. The invitation works once, fails closed when
missing or invalid, never exposes service credentials, and preserves a manual
fallback at every browser-to-desktop boundary.
