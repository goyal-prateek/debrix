#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
resolver="$script_dir/resolve-desktop-signing-mode.sh"

actual="$(env -i PATH="$PATH" DEBRIX_REQUIRE_DEVELOPER_ID=false "$resolver")"
[[ "$actual" == "ADHOC" ]]

if env -i PATH="$PATH" DEBRIX_REQUIRE_DEVELOPER_ID=true "$resolver" >/dev/null 2>&1; then
  echo "Required Developer ID unexpectedly accepted missing credentials" >&2
  exit 1
fi

if env -i PATH="$PATH" DEBRIX_REQUIRE_DEVELOPER_ID=false \
  APPLE_CERTIFICATE=partial "$resolver" >/dev/null 2>&1; then
  echo "Partial Apple credentials were unexpectedly accepted" >&2
  exit 1
fi

actual="$(
  env -i PATH="$PATH" DEBRIX_REQUIRE_DEVELOPER_ID=false \
    APPLE_CERTIFICATE=certificate \
    APPLE_CERTIFICATE_PASSWORD=password \
    APPLE_SIGNING_IDENTITY=identity \
    APPLE_TEAM_ID=team \
    APPLE_API_KEY=key \
    APPLE_API_ISSUER=issuer \
    APPLE_API_PRIVATE_KEY=private-key \
    "$resolver"
)"
[[ "$actual" == "DEVELOPER_ID" ]]

echo "Desktop signing-mode checks passed"
