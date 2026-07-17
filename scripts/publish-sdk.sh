#!/usr/bin/env bash
# Sync packages/sdk-python → public goyal-prateek/debrix-sdk via PR (not direct push to main).
#
# Monorepo is the source of truth (Option A). Day-to-day: edit packages/sdk-python only.
# When contributors land on the public repo later, revisit dual-flow / Option B.
#
# Usage:
#   ./scripts/publish-sdk.sh sync                 # open/update PR on public repo → main
#   ./scripts/publish-sdk.sh release              # tests + sync PR for a version bump
#   ./scripts/publish-sdk.sh release 0.1.0a3      # same, but require pyproject version match
#   ./scripts/publish-sdk.sh tag                  # after you merge the PR: tag main → PyPI CI
#   ./scripts/publish-sdk.sh tag 0.1.0a3          # same, require version match
#
# Prerequisites: gh auth, git push access to goyal-prateek/debrix-sdk, PyPI_API_TOKEN secret set.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SDK_SRC="${ROOT}/packages/sdk-python"
PUBLIC_REPO="${DEBRIX_SDK_REPO:-goyal-prateek/debrix-sdk}"
PUBLIC_URL="https://github.com/${PUBLIC_REPO}.git"
BASE_BRANCH="${DEBRIX_SDK_BRANCH:-main}"

die() {
  echo "error: $*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"
}

read_version() {
  local version
  version="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${SDK_SRC}/pyproject.toml" | head -1)"
  [[ -n "${version}" ]] || die "could not read version from packages/sdk-python/pyproject.toml"
  echo "${version}"
}

run_tests() {
  echo "→ running SDK tests"
  if command -v uv >/dev/null 2>&1; then
    (cd "${SDK_SRC}" && uv sync --group dev && uv run pytest -q)
  else
    (cd "${SDK_SRC}" && python -m pip install -e ".[dev]" && pytest -q)
  fi
}

# Open (or update) a PR that syncs the monorepo SDK tree into the public repo.
# Does not push to main — you merge the PR manually.
sync_public() {
  local work message version head_branch pr_url existing
  version="$(read_version)"
  message="${1:-Sync SDK ${version} from debrix monorepo}"
  head_branch="${DEBRIX_SDK_HEAD:-sync/sdk-${version}}"

  need git
  need rsync
  need gh
  [[ -d "${SDK_SRC}" ]] || die "SDK source not found: ${SDK_SRC}"

  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-sdk-sync.XXXXXX")"

  echo "→ cloning ${PUBLIC_REPO}@${BASE_BRANCH}"
  git clone --depth 1 --branch "${BASE_BRANCH}" "${PUBLIC_URL}" "${work}"

  echo "→ creating branch ${head_branch}"
  git -C "${work}" checkout -B "${head_branch}"

  echo "→ rsync ${SDK_SRC}/ → public checkout"
  rsync -a --delete \
    --exclude '.git/' \
    --exclude '.venv/' \
    --exclude '.pytest_cache/' \
    --exclude '__pycache__/' \
    --exclude '*.egg-info/' \
    --exclude 'dist/' \
    --exclude 'build/' \
    --exclude 'uv.lock' \
    --exclude '.DS_Store' \
    "${SDK_SRC}/" "${work}/"

  git -C "${work}" add -A
  if git -C "${work}" diff --cached --quiet; then
    existing="$(gh pr list --repo "${PUBLIC_REPO}" --head "${head_branch}" --base "${BASE_BRANCH}" --state open --json url -q '.[0].url' || true)"
    rm -rf "${work}"
    if [[ -n "${existing}" ]]; then
      echo "→ no new file changes; open PR already exists:"
      echo "  ${existing}"
      return 0
    fi
    echo "→ public ${BASE_BRANCH} already matches packages/sdk-python; nothing to PR"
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
- Sync \`packages/sdk-python\` from the private Debrix monorepo (source of truth).
- SDK version in this PR: \`${version}\`

## After merge
For a PyPI release (if this PR includes a version bump):

\`\`\`bash
./scripts/publish-sdk.sh tag
\`\`\`

That tags \`v${version}\` on \`${BASE_BRANCH}\` and triggers the publish workflow.
EOF
)"
  )"

  rm -rf "${work}"
  echo "✓ opened PR (merge manually):"
  echo "  ${pr_url}"
}

release_public() {
  local expected="${1:-}"
  local version

  version="$(read_version)"
  if [[ -n "${expected}" && "${expected}" != "${version}" ]]; then
    die "pyproject version is ${version}, expected ${expected}"
  fi

  run_tests
  sync_public "Release v${version}"
  echo
  echo "Next: merge the PR on ${PUBLIC_REPO}, then run:"
  echo "  ./scripts/publish-sdk.sh tag ${version}"
}

# Tag current public main after the sync PR is merged (triggers PyPI CI).
tag_public() {
  local expected="${1:-}"
  local version tag work

  need git

  version="$(read_version)"
  if [[ -n "${expected}" && "${expected}" != "${version}" ]]; then
    die "pyproject version is ${version}, expected ${expected}"
  fi

  tag="v${version}"
  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-sdk-tag.XXXXXX")"

  echo "→ cloning ${PUBLIC_REPO}@${BASE_BRANCH}"
  git clone --depth 1 --branch "${BASE_BRANCH}" "${PUBLIC_URL}" "${work}"

  if git -C "${work}" ls-remote --tags origin "refs/tags/${tag}" | grep -q "${tag}"; then
    rm -rf "${work}"
    die "tag ${tag} already exists on ${PUBLIC_REPO}"
  fi

  # Sanity: public main should already carry this version (PR merged).
  local public_version
  public_version="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${work}/pyproject.toml" | head -1)"
  if [[ "${public_version}" != "${version}" ]]; then
    rm -rf "${work}"
    die "public ${BASE_BRANCH} is ${public_version:-unknown}, monorepo is ${version} — merge the sync PR first"
  fi

  echo "→ creating tag ${tag} on ${BASE_BRANCH}"
  git -C "${work}" -c user.email="${GIT_AUTHOR_EMAIL:-gprateek015@gmail.com}" \
    -c user.name="${GIT_AUTHOR_NAME:-Prateek Goyal}" \
    tag -a "${tag}" -m "debrix ${version}"

  git -C "${work}" push origin "${tag}"
  rm -rf "${work}"
  echo "✓ pushed ${tag} — PyPI publish workflow should start on ${PUBLIC_REPO}"
  echo "  watch: gh run list --repo ${PUBLIC_REPO} --workflow=publish.yml --limit 1"
}

usage() {
  cat <<'EOF'
Usage:
  ./scripts/publish-sdk.sh sync
  ./scripts/publish-sdk.sh release [version]
  ./scripts/publish-sdk.sh tag [version]

sync     Copy packages/sdk-python → PR against goyal-prateek/debrix-sdk main
release  Run tests, then open/update that sync PR (you merge manually)
tag      After merge: tag v$VERSION on public main (triggers PyPI CI)

Environment:
  DEBRIX_SDK_REPO    default: goyal-prateek/debrix-sdk
  DEBRIX_SDK_BRANCH  default: main (PR base)
  DEBRIX_SDK_HEAD    default: sync/sdk-$VERSION (PR head branch)
EOF
}

main() {
  local cmd="${1:-}"
  shift || true

  case "${cmd}" in
    sync)
      sync_public "$@"
      ;;
    release)
      release_public "${1:-}"
      ;;
    tag)
      tag_public "${1:-}"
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
