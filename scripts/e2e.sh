#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
worktree_hash="$(printf '%s' "$root" | shasum -a 256 | cut -c1-12)"
base_hash="$(cd "$root" && shasum -a 256 Dockerfile.base backend/Cargo.toml backend/compat/chrono/Cargo.toml backend/compat/chrono/src/lib.rs backend/crates/*/Cargo.toml backend/Cargo.lock backend/rust-toolchain.toml | shasum -a 256 | cut -c1-16)"
project="mayyam-e2e-$worktree_hash"
export MAYYAM_E2E_BASE_IMAGE="mayyam-e2e-backend-base:$base_hash"
backend_hash="$(cd "$root" && { printf '%s\n' "$base_hash"; shasum -a 256 backend/Dockerfile.e2e; } | shasum -a 256 | cut -c1-16)"
frontend_hash="$(cd "$root" && shasum -a 256 frontend/Dockerfile.dev frontend/package.json frontend/package-lock.json | shasum -a 256 | cut -c1-16)"
export MAYYAM_E2E_BACKEND_IMAGE="mayyam-e2e-backend:$backend_hash"
export MAYYAM_E2E_FRONTEND_IMAGE="mayyam-e2e-frontend:$frontend_hash"
compose=(docker compose -p "$project" -f "$root/docker-compose.local.yml" -f "$root/docker-compose.e2e.yml")

case "${1:-}" in
  up)
    if ! docker image inspect "$MAYYAM_E2E_BASE_IMAGE" >/dev/null 2>&1; then
      docker build -f "$root/Dockerfile.base" -t "$MAYYAM_E2E_BASE_IMAGE" \
        --build-arg CARGO_BUILD_JOBS=1 \
        --build-arg CARGO_PROFILE_RELEASE_OPT_LEVEL=0 \
        --build-arg CARGO_PROFILE_RELEASE_CODEGEN_UNITS=256 "$root"
    fi
    if ! docker image inspect "$MAYYAM_E2E_BACKEND_IMAGE" >/dev/null 2>&1; then
      "${compose[@]}" build backend
    fi
    "${compose[@]}" up -d --no-build --wait --wait-timeout 1800 backend
    # PostgreSQL runs init scripts only on a new volume. Apply the idempotent
    # inventory migration when reusing an existing isolated test volume too.
    "${compose[@]}" exec -T postgres psql -U postgres -d mayyam -v ON_ERROR_STOP=1 \
      -f /docker-entrypoint-initdb.d/023_database_inventory_snapshots.sql
    backend_address="$("${compose[@]}" port backend 8085)"
    export MAYYAM_E2E_API_URL="http://$backend_address"
    if ! docker image inspect "$MAYYAM_E2E_FRONTEND_IMAGE" >/dev/null 2>&1; then
      "${compose[@]}" build frontend
    fi
    "${compose[@]}" up -d --no-build --wait --wait-timeout 180 frontend
    frontend_address="$("${compose[@]}" port frontend 3000)"
    ready=0
    for _ in {1..120}; do
      if curl --silent --fail --max-time 2 "http://$frontend_address/login" >/dev/null; then ready=1; break; fi
      sleep 1
    done
    if [[ "$ready" != 1 ]]; then
      echo 'Frontend did not become ready; inspect the isolated frontend logs.' >&2
      "${compose[@]}" logs --tail 50 frontend >&2
      exit 1
    fi
    printf 'Isolated frontend: http://%s\n' "$frontend_address"
    ;;
  test)
    frontend_address="$("${compose[@]}" port frontend 3000)"
    test -n "$frontend_address" || { echo 'Start this worktree with scripts/e2e.sh up first.' >&2; exit 1; }
    cd "$root/frontend"
    test -x node_modules/.bin/playwright || { echo 'Run npm ci --legacy-peer-deps in frontend first.' >&2; exit 1; }
    MAYYAM_E2E_URL="http://$frontend_address" npx playwright test --config playwright.smoke.config.ts
    ;;
  down)
    "${compose[@]}" down --remove-orphans
    ;;
  *) echo "Usage: bash scripts/e2e.sh {up|test|down}" >&2; exit 2 ;;
esac
