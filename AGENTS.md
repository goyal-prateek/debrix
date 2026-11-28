# Working on Debrix

Debrix is an MIT-licensed, local-first macOS debugger for AI agents. See README.md and SETUP.md for architecture, setup, and checks. Contributor instructions must be usable without access to private planning documents.

## Layout

- `apps/desktop`: React/TypeScript frontend and Rust/Tauri backend.
- `apps/landing`: optional Astro/Vue marketing site.
- `packages/design-system`: shared design tokens and styles.
- `packages/ports.json`: canonical default OTLP and MCP ports.
- `examples/real-agent-demo`: optional Python examples.

Install dependencies from the root using pnpm 10.12.4. Normal development must not require a sibling checkout, cloud credentials, or a private backend.

## Engineering rules

- Keep domain behavior in Rust services shared by desktop commands and MCP.
- Preserve immutable Failure evidence, provenance, and recovery guarantees.
- Never replace corrupt storage with an empty workspace or overwrite the failed source in place.
- Keep listeners bound to loopback. Validate untrusted input at the local API boundary.
- Never commit environment secrets, signing keys, databases, payload captures, or private planning documents.
- Preserve existing user data when changing schema or settings.
- Add meaningful regression coverage for behavior changes. Run the relevant frontend and Rust checks from SETUP.md.

### GitHub change control (mandatory)

- **Never push commits directly to `main`.** Every repository change must be
  made on a short-lived branch and merged through a pull request targeting
  `main`. This includes dependency fixes, version bumps, release preparation,
  hotfixes, documentation, workflow changes, and changes requested while a
  release is in progress.
- Do not treat permission to release, tag, deploy, or "continue" as permission
  to bypass the pull-request requirement. If release preparation discovers a
  required code or metadata change, stop, raise a PR, and wait for it to merge.
- Create release tags only after the release-preparation PR is merged, required
  `main` checks are green, and the local tag target exactly matches the intended
  commit already present on `origin/main`.
- Never move, replace, or force-push a release tag. If a tagged release needs a
  code change, prepare a new version through another PR and create a new tag
  after merge.

Preparing an open-source release does not authorize changing repository visibility or deploying the landing site. Keep the repository private until explicitly instructed otherwise.

## Decision log

- 2026-11-28: Prepare the desktop repository for an MIT open-source release. Remove private account authentication, Gate policy enforcement, private updater integration, and the admin portal. Local onboarding and storage recovery remain. No Python service or Logfire dependency is required.
