# Private cohort acceptance and go/no-go

- Release tag: ____________________
- Commit: ____________________
- Manifest SHA-256: ____________________
- Signing mode: `ADHOC` / `DEVELOPER_ID`
- Tester: ____________________
Date: ____________________

The machine acceptance result and this human checklist contain states and
stable codes only. Do not paste prompts, payloads, email, paths, tokens, OTPs,
or private URLs. Exact Failure IDs belong only in the reviewed PostHog Failure
event contract, not this checklist.

## Automated evidence

- [ ] Source acceptance result is `PASS`.
- [ ] Artifact acceptance result is `PASS`.
- [ ] Desktop and Landing CI passed on the exact tagged commit.
- [ ] DMG, updater archive, signature, manifest, guide, operations runbook,
      acceptance checklist, and known limitations are in one private draft
      prefix.
- [ ] Manifest hashes every packaged file.
- [ ] Release record remains `DRAFT` until this checklist reaches go.

## Friend acceptance

- [ ] Private link is accessible only to the selected cohort member.
- [ ] DMG hash and byte size match the manifest.
- [ ] Install completes using the signing-mode-specific instructions.
- [ ] First launch shows Debrix, not the DMG artwork file.
- [ ] Bare, malformed, unknown, expired, claimed, and revoked invitation paths
      present their specified safe states without exposing secrets.
- [ ] Invite OTP sign-in creates exactly one account under a concurrent retry.
- [ ] Automatic probe and handoff work; manual continue and copy/paste handoff
      fallbacks also work.
- [ ] Consumed-link installer recovery verifies an active account, downloads
      the current DMG, and can issue a fresh handoff.
- [ ] Revoked-account installer recovery cannot download or authenticate.
- [ ] Onboarding resumes correctly after one deliberate restart.
- [ ] Onboarding has five steps with no consent gate.
- [ ] Product analytics and crash reporting start on and have independent,
      accessible Privacy opt-outs; a prior explicit opt-out remains off.
- [ ] Python SDK sends a real local trace.
- [ ] IDE MCP connection reports listening and can read the trace.
- [ ] A real failed trace is promoted to a Failure.
- [ ] One controlled experiment records its decision and live transition.
- [ ] Hosted analytics shows exact deduplicated trace/span counts, one Failure
      promotion, multiple experiment attempts for that Failure ID, and one
      resolution after an offline/restart retry rehearsal.
- [ ] A real source change is recorded.
- [ ] No-override verification produces pass/fail/inconclusive correctly.
- [ ] Only no-override pass produces Fixed proof.
- [ ] Failure audit export succeeds with a durable receipt.
- [ ] Normal restart preserves the Failure and audit history.
- [ ] Optional update supports download/remind/skip.
- [ ] Required update blocks product UI but keeps safety actions.
- [ ] Diagnostics show the manifest signing mode and updater-key fingerprint.
- [ ] Recovery rehearsal preserves the failed source, restores a verified
      backup, and requires restart.
- [ ] No console/log/report contains a privacy canary.
- [ ] Sentry receives account ID/email and no Failure ID, installation ID,
      prompt, payload, path, request, stack, or free-form error.

## Support escalation template

```text
Debrix version:
Signing mode:
Support code:
Request ID (if shown):
Update policy:
Storage status:
Backup available/verified:
OTLP status:
MCP status:
Expected safe action:
Observed stable outcome:
```

Do not add free-form evidence, local paths, identity, or secrets.

## Go/no-go

GO requires:

- exact-commit CI and both machine acceptance phases green;
- all applicable checklist items green;
- no unresolved required-update, recovery, privacy, signing, or artifact-access
  issue;
- release publisher explicitly changes the verified draft to `PUBLISHED`.

NO-GO requires leaving the release as `DRAFT` or revoking it. Record only a
stable reason code and owner. A failed friend acceptance is never fixed by
deleting or rewriting local forensic data.

Final friend acceptance is owned by Prateek Goyal. Developer ID notarization
remains conditional until the complete Apple credential set is available.
