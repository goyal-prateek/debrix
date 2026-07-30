#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
desktop_root="$repo_root/apps/desktop"
frontend_dist="$desktop_root/dist"
app_path="${1:-}"

if rg -q '"(posthog-js|posthog-node|@sentry/[^"]+)"' \
  "$desktop_root/package.json" "$repo_root/pnpm-lock.yaml"; then
  echo "A browser telemetry SDK entered the desktop dependency graph" >&2
  exit 1
fi

if ! rg -q 'deny_unknown_fields' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "The closed Rust telemetry input contract is missing" >&2
  exit 1
fi

if ! rg -q 'process_person_profile: false' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "Personless analytics enforcement is missing" >&2
  exit 1
fi

if ! rg -q 'geoip_disable: true' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "Analytics geo-IP enrichment is not disabled" >&2
  exit 1
fi

if ! rg -q 'deny_unknown_fields' \
  "$desktop_root/src-tauri/src/crash_reporting.rs"; then
  echo "The closed Rust crash-report input contract is missing" >&2
  exit 1
fi

if rg -q 'sentry::|sentry_tauri|sentry-javascript|@sentry/' \
  "$desktop_root/src-tauri/src" "$desktop_root/src"; then
  echo "An automatic Sentry SDK or browser integration entered the desktop" >&2
  exit 1
fi

crash_envelope="$(
  sed -n '/^struct SentryEvent {$/,/^}$/p' \
    "$desktop_root/src-tauri/src/crash_reporting.rs"
)"
if rg -i -q \
  'exception|stack|path|url|request|breadcrumb|context|attachment|diagnostic|email|identity' \
  <<<"$crash_envelope"; then
  echo "A forbidden field entered the serialized crash envelope" >&2
  exit 1
fi

if ! rg -q 'ip_address: "0\.0\.0\.0"' \
  "$desktop_root/src-tauri/src/crash_reporting.rs"; then
  echo "Sentry IP-derived geography suppression is missing" >&2
  exit 1
fi

if [[ -d "$frontend_dist" ]] && rg -i -q \
  'us\.i\.posthog\.com|sentry\.io|phc_[[:alnum:]_]+|phx_[[:alnum:]_]+|sntrys_[[:alnum:]_]+' \
  "$frontend_dist"; then
  echo "Telemetry provider configuration leaked into the webview bundle" >&2
  exit 1
fi

if [[ -n "$app_path" ]]; then
  executable="$app_path/Contents/MacOS/Debrix"
  test -x "$executable"
  if strings "$executable" | rg -q \
    'phx_[[:alnum:]_]{16,}|sntrys_[[:alnum:]_]{16,}|BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY|service_role[[:space:]:=]'; then
    echo "A private management credential pattern was found in the app bundle" >&2
    exit 1
  fi
fi

echo "Desktop telemetry privacy checks passed."
