# Debrix Desktop

macOS Tauri + React app (proprietary).

Receives OTLP/HTTP on `127.0.0.1:17418` (`POST /v1/traces`) and MCP on `:17419` by default (canonical: [`packages/ports.json`](../../packages/ports.json)). Ports are configurable in Connections when busy. Persists into SQLite (`debrix.db` in the app data directory).

The desktop opens on the Failure Workspace: durable immutable evidence,
investigation notebooks, activity provenance, reproduction history, nested
diagnostic branches, and a canonical Verification tab. Verification records a
user-owned success contract and actual change, creates one-time managed
no-override launch bindings, stores immutable outcome/Fixed proof, and derives
rerunnable regression recipes.

The local MCP service exposes the same Rust verification and regression
lifecycle as Desktop, including immutable authoring, attempt/evidence reads,
typed validator results, the closed trace-predicate evaluator, regression
history, reruns, and Verification focus links. Debrix never runs the user's
project command, recipe, or external validator; the user or coding agent owns
that invocation. Traces remains the standalone run inbox and promotion source.
Tool Mocks, Connections, Appearance, and Data & Capture remain independent
workspaces.

See Notion → Engineering → APIs → OTLP Contract (root `AGENTS.md`) and
[examples/real-agent-demo](../../examples/real-agent-demo/).

## Prerequisites

- Node.js 20+
- pnpm 10+
- Rust toolchain (1.88+; `rustup update stable`)
- Xcode Command Line Tools

## Develop

```bash
pnpm install
pnpm tauri dev
```

## Build

```bash
pnpm tauri build
```

Release builds target Apple Silicon only and use the permanent bundle identifier
`io.debrix.app`. The checked-in baseline signs ad hoc; the protected release
workflow switches to Developer ID automatically only when the complete Apple
credential set is present.

## Private cohort installation

Until Developer ID credentials are configured, Debrix is distributed only to a
small manually supported cohort using an expiring private S3 link. These builds
are ad-hoc signed but not notarized.

1. Download the DMG and compare its SHA-256 with the value supplied separately
   by the Debrix operator.
2. Open the DMG and drag Debrix into Applications.
3. Try to open Debrix once. macOS will block the unnotarized application.
4. Open **System Settings → Privacy & Security**, find the Debrix warning, and
   choose **Open Anyway**.
5. Authenticate to macOS and confirm **Open**.

Do not disable Gatekeeper or remove quarantine attributes globally. Developer ID
releases instead require notarization, stapling, and a successful Gatekeeper
assessment in CI.

If startup reports a data migration diagnostic, stop and preserve both
`~/Library/Application Support/com.debrix.app` and
`~/Library/Application Support/io.debrix.app`. The old root is intentionally
left untouched for rollback; do not merge or delete either folder while
recovering.

## Release operations

The Gate plan and security policy remain canonical in Notion. The repository
enforces them as follows:

- `desktop-vX.Y.Z[-rc.N]` starts
  `.github/workflows/desktop-release.yml`.
- The Tauri version is canonical and must match the tag, Cargo package, desktop
  package, bundle identifier, and updater-key metadata.
- The workflow tests, builds, signs, verifies, uploads to the private
  `drafts/desktop/` S3 prefix, and creates a Gate `DRAFT`. It never publishes.
- `.github/workflows/desktop-release-state.yml` is the explicit protected
  publish/revoke action.
- `.github/workflows/desktop-config.yml` creates immutable remote-config
  versions.

Configure a protected `desktop-production` GitHub environment with:

- `TAURI_SIGNING_PRIVATE_KEY` and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`;
- `DESKTOP_GATE_PUBLISHER_TOKEN`;
- either no Apple secrets, or the complete set:
  `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`,
  `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`, `APPLE_API_KEY`,
  `APPLE_API_ISSUER`, and `APPLE_API_PRIVATE_KEY`.

Set the environment variable `DEBRIX_REQUIRE_DEVELOPER_ID=false` initially.
Change it to `true` after Apple membership and production credentials are ready.
Partial Apple credentials always fail.

Configure `DESKTOP_RELEASES_BUCKET`, `AWS_REGION`, and
`AWS_RELEASE_ROLE_ARN` as protected environment variables. The release
workflow assumes the least-privilege AWS role through GitHub OIDC; no
long-lived AWS key is stored in GitHub.

The permanent updater private key generated for this workspace is outside the
repository at `~/.tauri/debrix-updater.key`; its password is in the adjacent
mode-600 `.password` file. Copy both into the protected GitHub secrets and make
an encrypted offline recovery backup before the first cohort release. Losing
this key prevents shipping updates to existing installations.

See Notion → Product → Roadmap and Product → Architecture → Failure Workspace
Domain Model.
