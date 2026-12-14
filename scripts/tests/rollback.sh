#!/usr/bin/env bash
# Exercise a retained, schema-compatible worktree image, then restore the candidate.
set -euo pipefail
cd "$(dirname "$0")/../.."
previous=${1:?Pass the SHA256 image ID of a compatible retained worktree image}
[[ $previous =~ ^sha256:[a-f0-9]{64}$ ]]
plan=$(bash scripts/env worktree plan)
project=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["project"])' <<<"$plan")
[[ $project =~ ^mayyam-worktree-[a-f0-9]+$ ]]
export MAYYAM_STATE=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["state"])' <<<"$plan")
export PUBLISHED_PORT=0
candidate=$(docker inspect -f '{{.Image}}' "$project-app-1")
[[ $candidate != "$previous" ]]
for image in "$previous" "$candidate"; do
    [[ $(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$image") == worktree ]]
done
start_image() {
    APP_IMAGE="$1" docker compose --project-directory "$PWD" -p "$project" -f deploy/compose.worktree.yaml \
        up --no-build --no-deps --pull never --wait --wait-timeout 90 -d app
    [[ $(docker inspect -f '{{.Image}}' "$project-app-1") == "$1" ]]
    bash scripts/test integration
}
bash scripts/test recovery
trap 'start_image "$candidate"' EXIT
start_image "$previous"
trap - EXIT
start_image "$candidate"
echo 'Rollback and return to candidate verified against the same worktree database.'
