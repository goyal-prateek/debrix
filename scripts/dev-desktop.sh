#!/bin/sh
set -eu

if [ -f .env ]; then
  set -a
  . ./.env
  set +a
fi

exec pnpm --filter debrix-desktop tauri dev
