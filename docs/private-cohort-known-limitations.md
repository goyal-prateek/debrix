# Private cohort known limitations

This document is packaged with every private desktop release draft. It describes
the current production cohort boundary; it is not a list of exceptions to the
security or forensic-data guarantees.

- macOS support is Apple Silicon only.
- Until the complete Apple Developer credential set is configured, builds use a
  complete ad-hoc bundle signature. macOS requires the documented **Open
  Anyway** approval, and Apple notarization is unavailable.
- The Tauri updater signature remains mandatory in ad-hoc and Developer ID
  modes. A build without the permanent updater signature is not releasable.
- Access is invite-only. Passwordless email authentication requires network
  access for a new code or session refresh.
- A last valid remote policy may be used for at most 72 hours offline. Expired
  policy enters recovery mode without modifying local evidence.
- Release, authentication, remote configuration, and private download services
  use the production control plane. There is no hosted staging environment;
  release records remain `DRAFT` until explicit protected publication.
- Python SDK and IDE MCP setup can be deferred during onboarding. Debrix reports
  the resulting listener state as `NEEDS_ATTENTION`; it does not create fake
  traces or mark the connection successful.
- Product analytics and sanitized crash reporting are separate, enabled by
  default, independently optional, and limited to their documented schemas.
  Analytics uses Gate account ID/email and reviewed exact Failure IDs; Sentry
  uses account ID/email only. Session replay and browser autocapture are disabled.
- Final friend acceptance is a human release gate owned by Prateek Goyal.
- Developer ID signing, notarization, and stapling become mandatory only after
  the complete Apple membership credentials are available and
  `DEBRIX_REQUIRE_DEVELOPER_ID=true`.

If a release behaves outside these boundaries, leave it as `DRAFT` or revoke it.
Do not delete, rewrite, or upload the member's local forensic data to diagnose
the issue.
