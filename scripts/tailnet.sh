#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
cd "$root"
state="$root/.mayyam-tailnet"
project=mayyam-tailnet
compose=(docker compose --env-file "$state/deploy.env" -p "$project" -f "$root/docker-compose.tailnet.yml")

case "${1:-}" in
  up)
    tailscale=/Applications/Tailscale.app/Contents/MacOS/Tailscale
    [[ -x "$tailscale" ]] || { echo 'Tailscale app CLI not found.' >&2; exit 1; }
    tailnet_ip="$($tailscale ip -4)"
    [[ "$tailnet_ip" =~ ^100\.[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'No Tailscale IPv4 address found.' >&2; exit 1; }
    if [[ ! -f "$state/credentials.txt" ]]; then
      if [[ -n "$(docker ps -aq --filter label=com.docker.compose.project="$project")" ]] || docker volume inspect "${project}_app_data" >/dev/null 2>&1; then
        echo 'A Mayyam tailnet project or volume already exists without its local credentials; refusing to reuse it.' >&2
        exit 1
      fi
    fi
    if [[ -z "$(docker ps -q --filter label=com.docker.compose.project="$project" --filter label=com.docker.compose.service=web)" ]]; then
      python3 - "$tailnet_ip" <<'PY'
import socket, sys
s = socket.socket()
try:
    s.bind((sys.argv[1], 18765))
except OSError as error:
    raise SystemExit(f'Tailscale port 18765 is unavailable: {error}')
finally:
    s.close()
PY
    fi
    python3 scripts/tailnet-init.py
    worktree_hash="$(printf '%s' "$root" | shasum -a 256 | cut -c1-12)"
    source_container="mayyam-e2e-$worktree_hash-backend-1"
    recreate=0
    if [[ "$(docker inspect --format '{{.State.Running}}' "$source_container" 2>/dev/null || true)" == true ]]; then
      backend_image="$(docker inspect --format '{{.Config.Image}}' "$source_container")"
      source_digest="$(docker exec "$source_container" sha256sum /usr/src/app/target/release/mayyam | cut -d' ' -f1)"
      local_digest="$(shasum -a 256 "$state/mayyam" 2>/dev/null | cut -d' ' -f1 || true)"
      if [[ "$source_digest" != "$local_digest" ]]; then
        docker cp "$source_container:/usr/src/app/target/release/mayyam" "$state/mayyam.next"
        chmod 700 "$state/mayyam.next"
        mv "$state/mayyam.next" "$state/mayyam"
        recreate=1
      fi
    elif [[ -f "$state/mayyam" && -f "$state/deploy.env" ]]; then
      backend_image="$(sed -n 's/^MAYYAM_TAILNET_BACKEND_IMAGE=//p' "$state/deploy.env")"
      [[ -n "$backend_image" ]] || { echo 'Tailnet backend image is missing from local state.' >&2; exit 1; }
    else
      echo 'Start the isolated build first: bash scripts/e2e.sh up' >&2
      exit 1
    fi
    database_password="$(cat "$state/database-password")"
    umask 077
    printf 'MAYYAM_TAILNET_IP=%s\nMAYYAM_TAILNET_BACKEND_IMAGE=%s\nMAYYAM_TAILNET_DB_PASSWORD=%s\n' \
      "$tailnet_ip" "$backend_image" "$database_password" > "$state/deploy.env.tmp"
    mv "$state/deploy.env.tmp" "$state/deploy.env"
    [[ -x frontend/node_modules/.bin/react-scripts ]] || { echo 'Install frontend dependencies first: cd frontend && npm ci --legacy-peer-deps' >&2; exit 1; }
    (cd frontend && REACT_APP_API_URL="http://$tailnet_ip:18765" npm run build)
    if [[ "$recreate" == 1 ]]; then
      "${compose[@]}" up -d --force-recreate --wait --wait-timeout 180 postgres backend
    else
      "${compose[@]}" up -d --wait --wait-timeout 180 postgres backend
    fi
    # Only provision the initial account once, before publishing the web port.
    "${compose[@]}" exec -T postgres psql -U mayyam -d mayyam -v ON_ERROR_STOP=1 -q \
      -c 'CREATE TABLE IF NOT EXISTS _tailnet_bootstrap (id integer PRIMARY KEY);'
    provisioned="$("${compose[@]}" exec -T postgres psql -U mayyam -d mayyam -tAc 'SELECT count(*) FROM _tailnet_bootstrap WHERE id=1')"
    if [[ "$provisioned" == 0 ]]; then
      admin_hash="$(cat "$state/admin-bcrypt")"
      printf "BEGIN; UPDATE users SET password_hash = '%s' WHERE username = 'admin'; INSERT INTO _tailnet_bootstrap (id) VALUES (1); COMMIT;\n" "$admin_hash" |
        "${compose[@]}" exec -T postgres psql -U mayyam -d mayyam -v ON_ERROR_STOP=1 -q
    fi
    "${compose[@]}" up -d --wait --wait-timeout 120 web
    printf '\nMayyam: http://%s:18765\nCredentials: %s/credentials.txt\n' "$tailnet_ip" "$state"
    ;;
  down)
    [[ -f "$state/deploy.env" ]] || { echo 'No Mayyam tailnet deployment found.' >&2; exit 1; }
    "${compose[@]}" down --remove-orphans
    ;;
  status)
    [[ -f "$state/deploy.env" ]] || { echo 'No Mayyam tailnet deployment found.' >&2; exit 1; }
    "${compose[@]}" ps
    ;;
  *) echo 'Usage: bash scripts/tailnet.sh {up|status|down}' >&2; exit 2 ;;
esac
