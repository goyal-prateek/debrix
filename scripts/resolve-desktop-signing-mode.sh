#!/usr/bin/env bash
set -euo pipefail

apple_variables=(
  APPLE_CERTIFICATE
  APPLE_CERTIFICATE_PASSWORD
  APPLE_SIGNING_IDENTITY
  APPLE_TEAM_ID
  APPLE_API_KEY
  APPLE_API_ISSUER
  APPLE_API_PRIVATE_KEY
)

require_developer_id="${DEBRIX_REQUIRE_DEVELOPER_ID:-false}"
if [[ "$require_developer_id" != "true" && "$require_developer_id" != "false" ]]; then
  echo "DEBRIX_REQUIRE_DEVELOPER_ID must be true or false" >&2
  exit 1
fi

present=0
missing=()
for variable_name in "${apple_variables[@]}"; do
  if [[ -n "${!variable_name:-}" ]]; then
    present=$((present + 1))
  else
    missing+=("$variable_name")
  fi
done

if [[ "$present" -eq 0 ]]; then
  if [[ "$require_developer_id" == "true" ]]; then
    echo "Developer ID signing is required, but no Apple credentials are configured" >&2
    exit 1
  fi
  signing_mode="ADHOC"
elif [[ "$present" -ne "${#apple_variables[@]}" ]]; then
  echo "Partial Apple credential set; missing: ${missing[*]}" >&2
  exit 1
else
  signing_mode="DEVELOPER_ID"
fi

echo "$signing_mode"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  echo "mode=$signing_mode" >> "$GITHUB_OUTPUT"
fi
