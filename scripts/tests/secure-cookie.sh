#!/usr/bin/env bash
# Run the VPS cookie policy in an unpublished container on the disposable DB.
set -euo pipefail
cd "$(dirname "$0")/../.."
plan=$(bash scripts/env worktree plan)
project=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["project"])' <<<"$plan")
[[ $project =~ ^mayyam-worktree-[a-f0-9]+$ ]]
state=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["state"])' <<<"$plan")
image=$(docker inspect -f '{{.Image}}' "$project-app-1")
[[ $(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$image") == worktree ]]
umask 077
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
openssl genrsa -out "$tmp/test-key" 2048 2>/dev/null
mkdir "$tmp/public"
openssl rsa -in "$tmp/test-key" -pubout -out "$tmp/public/issuer.pem" 2>/dev/null
echo '{"origin":"https://staging.invalid","issuer":"https://issuer.invalid","subject":"operator"}' >"$tmp/public/policy.json"
chmod 755 "$tmp/public"
chmod 444 "$tmp/public/"*
start_preview() {
    id=$(docker run -d --rm --network "${project}_database" --read-only --cap-drop ALL \
    --security-opt no-new-privileges --tmpfs /tmp:rw,nosuid,nodev,noexec,size=128m \
    --memory 1536m --pids-limit 256 --init -v "$state/app:/run/private:ro" \
    -v "$1:/run/identity:ro" -e MAYYAM_DEPLOYMENT=staging "$image")
    trap 'docker stop -t 5 "$id" >/dev/null || true; rm -rf "$tmp"' EXIT
    for attempt in {1..60}; do
        if docker exec "$id" curl -fsS http://127.0.0.1:8080/health >/dev/null 2>&1; then break; fi
        sleep 1
    done
    docker exec "$id" curl -fsS http://127.0.0.1:8080/health >/dev/null
}
# A healthy process with an absent gateway configuration must deny direct access.
mkdir "$tmp/empty"
chmod 755 "$tmp/empty"
start_preview "$tmp/empty"
python3 scripts/tests/vps_identity.py "$state/admin-password" "$id" "$tmp/test-key" "$project-db-1" missing-policy
docker stop -t 5 "$id" >/dev/null
trap 'rm -rf "$tmp"' EXIT
start_preview "$tmp/public"
python3 scripts/tests/vps_identity.py "$state/admin-password" "$id" "$tmp/test-key" "$project-db-1"
openssl req -new -x509 -key "$tmp/test-key" -out "$tmp/cert.pem" -days 1 -subj /CN=staging.invalid
version=$(cd frontend && node -p 'require("playwright/package.json").version')
docker run --rm --network "${project}_database" --shm-size=768m \
    -v "$PWD/frontend:/app:ro" -v "$PWD/scripts/tests/vps_browser.cjs:/browser.cjs:ro" \
    -v "$tmp/test-key:/fixtures/test-key:ro" -v "$tmp/cert.pem:/fixtures/cert.pem:ro" \
    -v "$state/admin-password:/fixtures/password:ro" -e APP_HOST="$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$id")" \
    "mcr.microsoft.com/playwright:v$version-noble" node /browser.cjs
