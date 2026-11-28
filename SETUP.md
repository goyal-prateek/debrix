# Local development setup

## Prerequisites

- macOS. Apple Silicon is the tested CI target; other platforms are not currently verified.
- Node.js 22.23.4 or newer and pnpm **10.12.4** (the root `packageManager` value).
- A current stable Rust toolchain with `cargo`, `rustfmt`, and `clippy`.
- Xcode Command Line Tools: `xcode-select --install`.
- Python 3.11+ and `uv` only if running the agent examples.

Install pnpm through your preferred Node package manager or Corepack. Run all workspace commands below from this repository's root.

## Install and run

```sh
pnpm install --frozen-lockfile
pnpm dev:desktop
```

The first Rust build can take several minutes. The desktop opens directly into local onboarding and the debugger. No login, cloud service, database server, signing credential, or `.env` is required.

For UI development without a native window:

```sh
pnpm --filter debrix-desktop dev
```

This starts Vite on port 1420. Native commands require Tauri; use `pnpm dev:desktop` for working ingestion, persistence, recovery, and MCP.

## Environment configuration

Optional build settings are listed in [`.env.template`](.env.template). To use them:

```sh
cp .env.template .env
```

`pnpm dev:desktop` loads the root `.env` into the Rust build environment. Other `tauri` commands do not automatically load it. Environment files are ignored by Git; never put credentials in a `VITE_*` variable because it is exposed to browser code.

- `DEBRIX_POSTHOG_PROJECT_TOKEN`: optional public PostHog ingestion token for a custom build. Analytics also needs an installation identity; community builds do not create an account/installation identity and therefore do not enqueue attributed analytics.
- `DEBRIX_SENTRY_DSN`: optional public Sentry ingestion DSN for a custom build. Unset means no crash delivery.
- `DEBRIX_SIGNING_MODE`: diagnostic signing label (`ADHOC` by default); it does not configure code signing.

Leave provider values empty for local-only builds. Logfire exists only in the separate Python service and is not installed or configured by this repository.

The optional landing site needs no environment variables or hosted API. Its source and setup links are configured in `apps/landing/src/config/site.ts`.

## Build a desktop bundle

```sh
pnpm --filter debrix-desktop tauri build
```

Output is under `apps/desktop/src-tauri/target/release/bundle/`. The checked-in configuration builds ad-hoc signed macOS app/DMG bundles without private updater keys or an update service. Public signed/notarized distribution needs maintainer-owned Apple credentials and a separate release process.

## Run checks

```sh
pnpm test
pnpm build:desktop
cargo fmt --manifest-path apps/desktop/src-tauri/Cargo.toml --all --check
cargo clippy --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets
```

The optional landing site can be run with `pnpm dev:landing`, built with `pnpm build:landing`, and linted with `pnpm lint`.

## Agent examples

```sh
cd examples/real-agent-demo
cp .env.example .env
uv sync --group dev
uv run debrix-real-demo run travel
```

Set your own `OPENROUTER_API_KEY` and an explicitly pinned OpenRouter model ID in `DEBRIX_DEMO_MODEL` in the example's `.env` before running it. Real model calls may incur provider charges. The desktop itself requires no model credentials. See the [example README](examples/real-agent-demo/README.md) for the other scenarios.

## Storage and recovery

Debrix uses the `io.debrix.app` application data directory (normally `~/Library/Application Support/io.debrix.app` on macOS). The earlier `com.debrix.app` directory is preserved when migrating existing installations.

If startup reports an integrity failure, use the recovery screen to inspect or restore a verified backup. Preserve both data directories while investigating; do not delete a database to bypass a recovery warning. Diagnostics exports omit prompts, payloads, and account data.

## Troubleshooting

- **Missing `cargo` or linker:** install Rust and Xcode Command Line Tools, then reopen your shell.
- **Node version errors:** use Node.js 22.23.4+ and reinstall dependencies from the root.
- **Port already in use:** change OTLP/MCP ports in Connections and update clients. Close an older Debrix instance if it owns the ports.
- **No traces:** keep the desktop open, verify the SDK endpoint and call `force_flush()` before a short script exits.
- **Tauri commands unavailable in browser:** launch the native app with `pnpm dev:desktop`.
