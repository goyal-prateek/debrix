# Debrix private cohort guide

- Guide version: 1
- Platform: macOS on Apple Silicon
- Bundle identifier: `io.debrix.app`
Support and privacy: `gprateek015@gmail.com`

This guide is distributed only with a private Debrix release draft. It does not
grant access to an artifact; cohort membership and short-lived download access
remain separate.

## Install

1. Download the DMG through the private link provided for your invited account.
2. Verify that the DMG filename, byte size, and SHA-256 match the release
   manifest.
3. Open the DMG and drag **Debrix** to **Applications**. Ignore
   `VolumeIcon.icns` if Finder shows it; that is DMG window artwork, not another
   application.
4. Eject the Debrix volume before launching the installed copy.

The release manifest declares one signing mode:

- `DEVELOPER_ID`: open Debrix normally. The release workflow has required
  Developer ID signature, notarization, stapling, Gatekeeper assessment, and
  updater-signature validation.
- `ADHOC`: the app has a complete ad-hoc code signature and a mandatory Tauri
  updater signature, but it is not Apple-notarized. On first launch, macOS may
  block it. In **System Settings → Privacy & Security**, review the blocked
  Debrix notice and choose **Open Anyway**, then confirm **Open**. Never disable
  Gatekeeper globally and never run a command that removes quarantine from an
  unrelated file.

If the signing mode shown by Debrix Diagnostics differs from the manifest, stop
and contact support.

## Sign in and onboarding

1. Use the exact address invited by the cohort operator.
2. Enter the six-digit email code. Debrix never asks for a password.
3. Review the local-data promise. Prompts, evidence, payloads, experiments,
   audit history, and Fixed proof remain on the Mac.
4. Choose product-analytics and crash-report consent separately. Both are
   optional and default off.
5. Connect the Python SDK:

   ```python
   pip install debrix
   from debrix import configure
   configure(endpoint="http://127.0.0.1:17418", batch=False)
   ```

6. Connect an IDE over the local MCP URL shown by onboarding. OTLP ingestion and
   MCP are separate local services.
7. Run system diagnostics and review any `NEEDS_ATTENTION` result.
8. Complete onboarding. Progress is stored atomically and resumes after restart.

Onboarding does not create sample traces or upload evidence. SDK and MCP setup
may be explicitly deferred and completed later from **Connections**.

## Updates

- Patch and minor releases are optional. Choose **Download**, **Remind
  tomorrow**, or **Skip**.
- Major releases and versions below the minimum supported version are required.
  Product UI stays blocked while update, authentication, diagnostics, recovery,
  and sign-out remain available.
- The updater accepts only a five-minute, Gate-authorized redirect to the
  private artifact bucket and verifies the permanent Tauri signature before
  installing.
- If an update is revoked, it disappears from future policy responses. Do not
  reuse an old private link.

## Diagnostics and recovery

Open **Settings → Diagnostics & Support** for:

- app/macOS version, signing mode, and updater-key SHA-256;
- Gate/auth/update status and bounded request IDs;
- OTLP/MCP status and local byte totals;
- database status and recovery-backup freshness;
- audited diagnostic export, backup verification, and data-folder reveal.

The report excludes prompts, payloads, evidence, paths, email, account and
installation IDs, tokens, and artifact URLs.

If Debrix opens in recovery-only mode:

1. Record the stable recovery code.
2. Confirm **Failed source: Preserved**.
3. Inspect the latest recovery backup.
4. Choose **Restore verified backup** only after inspection passes.
5. Restart Debrix when `RECOVERY_RESTART_REQUIRED` appears.
6. Confirm the expected Failure and a fresh verified backup.

Restore validates a separate candidate, quarantines the failed database plus
WAL/SHM sidecars, and never overwrites the failed source in place. Do not delete,
merge, or copy live SQLite files manually.

## Privacy and support

Privacy notice: <https://debrix.io/privacy>
Support: `gprateek015@gmail.com`
Send only the stable support code, bounded request ID, and audited diagnostics
export. Do not send a Debrix database, payload object, prompt, screenshot of
evidence, local path, token, OTP, private download link, or raw invite email.
