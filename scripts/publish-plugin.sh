#!/usr/bin/env bash
# Sync apps/ide-plugin → public goyal-prateek/debrix-plugin via PR (not direct push to main).
#
# Usage:
#   ./scripts/publish-plugin.sh sync              # open/update PR → public main
#   ./scripts/publish-plugin.sh sync "msg"        # custom commit/PR title
#   ./scripts/publish-plugin.sh bootstrap         # create public repo + push main (once)
#
# Prerequisites: gh auth, git push access to goyal-prateek/debrix-plugin.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGIN_SRC="${ROOT}/apps/ide-plugin"
PUBLIC_REPO="${DEBRIX_PLUGIN_REPO:-goyal-prateek/debrix-plugin}"
PUBLIC_URL="https://github.com/${PUBLIC_REPO}.git"
BASE_BRANCH="${DEBRIX_PLUGIN_BRANCH:-main}"

die() {
  echo "error: $*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"
}

read_version() {
  local version
  version="$(
    python3 -c "
import json,sys
print(json.load(open('${PLUGIN_SRC}/.cursor-plugin/plugin.json'))['version'])
" 2>/dev/null || true
  )"
  [[ -n "${version}" ]] || die "could not read version from apps/ide-plugin/.cursor-plugin/plugin.json"
  echo "${version}"
}

rsync_plugin() {
  local dest="$1"
  rsync -a --delete \
    --exclude '.git/' \
    --exclude '.DS_Store' \
    "${PLUGIN_SRC}/" "${dest}/"
}

# First-time: create the public repo (if needed) and push apps/ide-plugin to main.
bootstrap_public() {
  local work version
  need git
  need rsync
  need gh

  [[ -d "${PLUGIN_SRC}" ]] || die "plugin source not found: ${PLUGIN_SRC}"
  version="$(read_version)"

  if ! gh repo view "${PUBLIC_REPO}" >/dev/null 2>&1; then
    echo "→ creating public repo ${PUBLIC_REPO}"
    gh repo create "${PUBLIC_REPO}" \
      --public \
      --description "Debrix IDE plugin for Cursor, Claude Code, and Codex" \
      --homepage "https://github.com/${PUBLIC_REPO}"
  else
    echo "→ ${PUBLIC_REPO} already exists"
  fi

  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-plugin-bootstrap.XXXXXX")"
  echo "→ staging plugin tree in ${work}"
  mkdir -p "${work}"
  rsync_plugin "${work}"

  git -C "${work}" init -b "${BASE_BRANCH}"
  git -C "${work}" -c user.email="${GIT_AUTHOR_EMAIL:-gprateek015@gmail.com}" \
    -c user.name="${GIT_AUTHOR_NAME:-Prateek Goyal}" \
    add -A
  git -C "${work}" -c user.email="${GIT_AUTHOR_EMAIL:-gprateek015@gmail.com}" \
    -c user.name="${GIT_AUTHOR_NAME:-Prateek Goyal}" \
    commit -m "Initial Debrix IDE plugin v${version}"
  git -C "${work}" remote add origin "${PUBLIC_URL}"
  echo "→ pushing ${BASE_BRANCH}"
  git -C "${work}" push -u origin "${BASE_BRANCH}"
  rm -rf "${work}"

  echo "✓ public plugin repo ready:"
  echo "  https://github.com/${PUBLIC_REPO}"
  echo "  submit to Cursor: https://cursor.com/marketplace/publish"
}

# Open (or update) a PR that syncs the monorepo plugin tree into the public repo.
sync_public() {
  local work message version head_branch pr_url existing
  version="$(read_version)"
  message="${1:-Update Debrix IDE plugin to ${version}}"
  head_branch="${DEBRIX_PLUGIN_HEAD:-sync/plugin-${version}}"

  need git
  need rsync
  need gh
  [[ -d "${PLUGIN_SRC}" ]] || die "plugin source not found: ${PLUGIN_SRC}"

  if ! gh repo view "${PUBLIC_REPO}" >/dev/null 2>&1; then
    die "${PUBLIC_REPO} does not exist — run: ./scripts/publish-plugin.sh bootstrap"
  fi

  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-plugin-sync.XXXXXX")"

  echo "→ cloning ${PUBLIC_REPO}@${BASE_BRANCH}"
  git clone --depth 1 --branch "${BASE_BRANCH}" "${PUBLIC_URL}" "${work}"

  echo "→ creating branch ${head_branch}"
  git -C "${work}" checkout -B "${head_branch}"

  echo "→ rsync ${PLUGIN_SRC}/ → public checkout"
  rsync_plugin "${work}"

  git -C "${work}" add -A
  if git -C "${work}" diff --cached --quiet; then
    existing="$(gh pr list --repo "${PUBLIC_REPO}" --head "${head_branch}" --base "${BASE_BRANCH}" --state open --json url -q '.[0].url' || true)"
    rm -rf "${work}"
    if [[ -n "${existing}" ]]; then
      echo "→ no new file changes; open PR already exists:"
      echo "  ${existing}"
      return 0
    fi
    echo "→ public ${BASE_BRANCH} already matches apps/ide-plugin; nothing to PR"
    return 0
  fi

  git -C "${work}" -c user.email="${GIT_AUTHOR_EMAIL:-gprateek015@gmail.com}" \
    -c user.name="${GIT_AUTHOR_NAME:-Prateek Goyal}" \
    commit -m "${message}"

  echo "→ pushing ${head_branch} (not ${BASE_BRANCH})"
  git -C "${work}" push -u origin "HEAD:${head_branch}" --force-with-lease

  existing="$(gh pr list --repo "${PUBLIC_REPO}" --head "${head_branch}" --base "${BASE_BRANCH}" --state open --json url -q '.[0].url' || true)"
  if [[ -n "${existing}" ]]; then
    rm -rf "${work}"
    echo "✓ updated branch ${head_branch}; existing PR:"
    echo "  ${existing}"
    return 0
  fi

  echo "→ opening PR ${head_branch} → ${BASE_BRANCH}"
  pr_url="$(
    gh pr create \
      --repo "${PUBLIC_REPO}" \
      --base "${BASE_BRANCH}" \
      --head "${head_branch}" \
      --title "${message}" \
      --body "$(cat <<EOF
## Summary
- Update the public Debrix IDE plugin to \`${version}\`

## Test plan
- [ ] \`.cursor-plugin/plugin.json\` validates locally under \`~/.cursor/plugins/local\`
- [ ] MCP still points at \`http://127.0.0.1:17419/mcp\`
EOF
)"
  )"

  rm -rf "${work}"
  echo "✓ opened PR (merge manually):"
  echo "  ${pr_url}"
}

usage() {
  cat <<'EOF'
Usage:
  ./scripts/publish-plugin.sh bootstrap
  ./scripts/publish-plugin.sh sync [message]

bootstrap  Create goyal-prateek/debrix-plugin (if needed) and push main once
sync       Copy apps/ide-plugin → PR against public main

Environment:
  DEBRIX_PLUGIN_REPO    default: goyal-prateek/debrix-plugin
  DEBRIX_PLUGIN_BRANCH  default: main
  DEBRIX_PLUGIN_HEAD    default: sync/plugin-$VERSION
EOF
}

main() {
  local cmd="${1:-}"
  shift || true

  case "${cmd}" in
    bootstrap)
      bootstrap_public
      ;;
    sync)
      sync_public "${1:-}"
      ;;
    -h | --help | help)
      usage
      ;;
    "")
      usage
      exit 1
      ;;
    *)
      usage
      die "unknown command: ${cmd}"
      ;;
  esac
}

main "$@"
