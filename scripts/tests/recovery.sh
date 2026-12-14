#!/usr/bin/env bash
# Restore an isolated worktree snapshot without exposing a port or writing a dump to disk.
set -euo pipefail
cd "$(dirname "$0")/../.."
project=$(bash scripts/env worktree plan | python3 -c 'import json,sys; print(json.load(sys.stdin)["project"])')
[[ $project =~ ^mayyam-worktree-[a-f0-9]+$ ]]
db=$project-db-1
image=$(docker inspect -f '{{.Image}}' "$db")
# No network and no host mounts. Use only the temporary server's local Unix socket.
scratch=$(docker run -d --rm --network none --read-only --user 999:999 --cap-drop ALL \
    --security-opt no-new-privileges --memory 768m --tmpfs /tmp \
    --tmpfs /var/run/postgresql:uid=999,gid=999 --tmpfs /var/lib/postgresql:uid=999,gid=999,size=512m \
    -e POSTGRES_HOST_AUTH_METHOD=trust -e POSTGRES_USER=mayyam "$image" -c listen_addresses='')
trap 'docker stop -t 5 "$scratch" >/dev/null' EXIT
for attempt in {1..60}; do
    if docker exec "$scratch" sh -c 'test "$(cat /proc/1/comm)" = postgres && pg_isready -U mayyam' >/dev/null; then break; fi
    sleep 1
done
docker exec "$db" pg_dump -U mayyam -Fc mayyam |
    docker exec -i "$scratch" pg_restore --exit-on-error --no-owner --no-acl -U mayyam -d mayyam
fingerprint() {
    docker exec "$1" psql -XAt -v ON_ERROR_STOP=1 -U mayyam -d mayyam -c "
        SELECT count(*), md5(string_agg(filename, ',' ORDER BY filename)) FROM _mayyam_migrations;
        SELECT count(*) FROM mayyam_bootstrap WHERE id=1;
        SELECT count(*) FROM users WHERE username='admin' AND active AND length(password_hash)=60;"
}
source_data=$(fingerprint "$db")
[[ "$source_data" == *$'\n1\n1' && "$source_data" == "$(fingerprint "$scratch")" ]]
echo 'Isolated PostgreSQL restore verified migration history, bootstrap and active administrator.'
