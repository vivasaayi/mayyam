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
id=$(docker run -d --rm --network "${project}_database" --read-only --cap-drop ALL \
    --security-opt no-new-privileges --tmpfs /tmp:rw,nosuid,nodev,noexec,size=128m \
    --memory 1536m --pids-limit 256 --init -v "$state/app:/run/private:ro" \
    -e MAYYAM_DEPLOYMENT=staging "$image")
trap 'docker stop -t 5 "$id" >/dev/null' EXIT
for attempt in {1..60}; do
    if docker exec "$id" curl -fsS http://127.0.0.1:8080/health >/dev/null 2>&1; then break; fi
    sleep 1
done
python3 - "$state/admin-password" "$id" <<'PY'
import json, subprocess, sys
from pathlib import Path
login = json.dumps(dict(username="admin",password=Path(sys.argv[1]).read_text().strip()))
headers = subprocess.check_output([
    'docker','exec','-i',sys.argv[2],'curl','-fsS','--data-binary','@-',
    '-H','Content-Type: application/json','-H','Host: staging.invalid',
    '-H','Origin: https://staging.invalid','-D','-','-o','/dev/null',
    'http://127.0.0.1:8080/api/auth/login'], input=login, text=True)
cookies = [line.lower().strip() for line in headers.splitlines() if line.lower().startswith("set-cookie: ")]
assert len(cookies) == 1 and cookies[0].startswith("set-cookie: __host-mayyam=")
attrs = set(cookies[0].split("; ")[1:])
assert {"httponly","secure","samesite=strict","path=/"} <= attrs
assert not any(a.startswith("domain=") for a in attrs)
print("VPS cookie attributes verified on disposable worktree data.")
PY
