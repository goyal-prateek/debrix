#!/usr/bin/env bash
# Sync packages/sdk-python → public goyal-prateek/debrix-sdk, optionally tag for PyPI.
#
# Monorepo is the source of truth (Option A). Day-to-day: edit packages/sdk-python only.
# When contributors land on the public repo later, revisit dual-flow / Option B.
#
# Usage:
#   ./scripts/publish-sdk.sh sync                 # push SDK tree to public main
#   ./scripts/publish-sdk.sh release              # sync + tag v$VERSION from pyproject (PyPI CI)
#   ./scripts/publish-sdk.sh release 0.1.0a3      # same, but require pyproject version match
#
# Prerequisites: git push access to goyal-prateek/debrix-sdk, PyPI_API_TOKEN secret set.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SDK_SRC="${ROOT}/packages/sdk-python"
PUBLIC_REPO="${DEBRIX_SDK_REPO:-goyal-prateek/debrix-sdk}"
PUBLIC_URL="https://github.com/${PUBLIC_REPO}.git"
BRANCH="${DEBRIX_SDK_BRANCH:-main}"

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

sync_public() {
  local work message version
  version="$(read_version)"
  message="${1:-Sync SDK ${version} from debrix monorepo}"

  need git
  need rsync
  [[ -d "${SDK_SRC}" ]] || die "SDK source not found: ${SDK_SRC}"

  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-sdk-sync.XXXXXX")"

  echo "→ cloning ${PUBLIC_REPO}@${BRANCH}"
  git clone --depth 1 --branch "${BRANCH}" "${PUBLIC_URL}" "${work}"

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
    echo "→ public repo already up to date"
    rm -rf "${work}"
    return 0
  fi

  git -C "${work}" -c user.email="${GIT_AUTHOR_EMAIL:-gprateek015@gmail.com}" \
    -c user.name="${GIT_AUTHOR_NAME:-Prateek Goyal}" \
    commit -m "${message}"

  echo "→ pushing ${BRANCH}"
  git -C "${work}" push origin "HEAD:${BRANCH}"
  rm -rf "${work}"
  echo "✓ synced https://github.com/${PUBLIC_REPO}"
}

release_public() {
  local expected="${1:-}"
  local version tag work

  need git

  version="$(read_version)"
  if [[ -n "${expected}" && "${expected}" != "${version}" ]]; then
    die "pyproject version is ${version}, expected ${expected}"
  fi

  tag="v${version}"
  run_tests
  sync_public "Release ${tag}"

  work="$(mktemp -d "${TMPDIR:-/tmp}/debrix-sdk-tag.XXXXXX")"
  git clone --depth 1 --branch "${BRANCH}" "${PUBLIC_URL}" "${work}"

  if git -C "${work}" ls-remote --tags origin "refs/tags/${tag}" | grep -q "${tag}"; then
    rm -rf "${work}"
    die "tag ${tag} already exists on ${PUBLIC_REPO}"
  fi

  echo "→ creating tag ${tag}"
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

sync     Copy packages/sdk-python → goyal-prateek/debrix-sdk (main)
release  Run tests, sync, tag v$VERSION from pyproject.toml, push tag (triggers PyPI CI)

Environment:
  DEBRIX_SDK_REPO    default: goyal-prateek/debrix-sdk
  DEBRIX_SDK_BRANCH  default: main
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
