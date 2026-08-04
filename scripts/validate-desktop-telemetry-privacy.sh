#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
desktop_root="$repo_root/apps/desktop"
frontend_dist="$desktop_root/dist"
app_path="${1:-}"

matches() {
  local ignore_case=false
  if [[ "${1:-}" == "-i" ]]; then
    ignore_case=true
    shift
  fi
  local pattern="$1"
  shift

  if command -v rg >/dev/null 2>&1; then
    local rg_options=(-q)
    if [[ "$ignore_case" == true ]]; then
      rg_options+=(-i)
    fi
    rg "${rg_options[@]}" -- "$pattern" "$@"
    return
  fi

  local grep_options=(-E -q)
  if [[ "$ignore_case" == true ]]; then
    grep_options+=(-i)
  fi
  if (( $# > 0 )); then
    grep_options+=(-R)
  fi
  grep "${grep_options[@]}" -- "$pattern" "$@"
}

if matches '"(posthog-js|posthog-node|@sentry/[^"]+)"' \
  "$desktop_root/package.json" "$repo_root/pnpm-lock.yaml"; then
  echo "A browser telemetry SDK entered the desktop dependency graph" >&2
  exit 1
fi

if ! matches 'deny_unknown_fields' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "The closed Rust telemetry input contract is missing" >&2
  exit 1
fi

if ! matches 'process_person_profile: row\.attribution_kind == "account"' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "Identified account analytics enforcement is missing" >&2
  exit 1
fi

if ! matches '\$set_once' "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "PostHog identify does not use set-once person properties" >&2
  exit 1
fi

if ! matches 'geoip_disable: true' \
  "$desktop_root/src-tauri/src/telemetry.rs"; then
  echo "Analytics geo-IP enrichment is not disabled" >&2
  exit 1
fi

if ! matches 'deny_unknown_fields' \
  "$desktop_root/src-tauri/src/crash_reporting.rs"; then
  echo "The closed Rust crash-report input contract is missing" >&2
  exit 1
fi

if matches 'sentry::|sentry_tauri|sentry-javascript|@sentry/' \
  "$desktop_root/src-tauri/src" "$desktop_root/src"; then
  echo "An automatic Sentry SDK or browser integration entered the desktop" >&2
  exit 1
fi

crash_envelope="$(
  sed -n '/^struct SentryEvent {$/,/^}$/p' \
    "$desktop_root/src-tauri/src/crash_reporting.rs"
)"
if matches -i \
  'exception|stack|path|url|request|breadcrumb|context|attachment|diagnostic' \
  <<<"$crash_envelope"; then
  echo "A forbidden field entered the serialized crash envelope" >&2
  exit 1
fi

sentry_user="$({ sed -n '/^struct SentryUser {$/,/^}$/p' \
  "$desktop_root/src-tauri/src/crash_reporting.rs"; })"
if ! matches 'id: Option<Uuid>' <<<"$sentry_user" \
  || ! matches 'email: Option<String>' <<<"$sentry_user" \
  || matches -i 'failure|installation|trace|span' <<<"$sentry_user"; then
  echo "Sentry user identity is outside the reviewed account ID/email shape" >&2
  exit 1
fi

outbox_schema="$({ sed -n '/^pub const MIGRATION_V18:/,/^"#;/p' \
  "$desktop_root/src-tauri/src/db/analytics.rs"; })"
if matches -i \
  '^[[:space:]]+(email|trace_id|span_id|prompt|payload|url|path|free_form_error)[[:space:]]' \
  <<<"$outbox_schema"; then
  echo "Forensic or person content entered the durable analytics outbox" >&2
  exit 1
fi

if ! matches 'ip_address: "0\.0\.0\.0"' \
  "$desktop_root/src-tauri/src/crash_reporting.rs"; then
  echo "Sentry IP-derived geography suppression is missing" >&2
  exit 1
fi

if [[ -d "$frontend_dist" ]] && matches -i \
  'us\.i\.posthog\.com|sentry\.io|phc_[[:alnum:]_]+|phx_[[:alnum:]_]+|sntrys_[[:alnum:]_]+' \
  "$frontend_dist"; then
  echo "Telemetry provider configuration leaked into the webview bundle" >&2
  exit 1
fi

if [[ -n "$app_path" ]]; then
  executable="$app_path/Contents/MacOS/Debrix"
  test -x "$executable"
  if strings "$executable" | matches \
    'phx_[[:alnum:]_]{16,}|sntrys_[[:alnum:]_]{16,}|BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY|service_role[[:space:]:=]'; then
    echo "A private management credential pattern was found in the app bundle" >&2
    exit 1
  fi
fi

echo "Desktop telemetry privacy checks passed."
