#!/usr/bin/env bash
# Exercise publication retry and malformed registry responses without pushing.
set -euo pipefail
export RUNNER_TEMP=$(mktemp -d)
trap 'rm -rf "$RUNNER_TEMP"' EXIT
export REPOSITORY=example.invalid/test/image GITHUB_SHA="$(git rev-parse HEAD)"
export DOCKER_CONFIG="$RUNNER_TEMP" GITHUB_STEP_SUMMARY="$RUNNER_TEMP/summary"
export PATH="$RUNNER_TEMP:$PATH"
cat > "$RUNNER_TEMP/docker" <<'SH'
#!/bin/sh
case "$1" in
  inspect) echo 'sha256:fixture' ;;
  pull) echo "$2" > "$RUNNER_TEMP/pull" ;;
  image) printf '[{"Os":"linux","Architecture":"amd64","Config":{"User":"10001:10001","Labels":{"org.opencontainers.image.revision":"%s"}}}]' "$GITHUB_SHA" ;;
  *) exit 1 ;;
esac
SH
cat > "$RUNNER_TEMP/skopeo" <<'SH'
#!/bin/sh
if ! test -e "$RUNNER_TEMP/tried"; then
  touch "$RUNNER_TEMP/tried"
  echo 'unknown blob' >&2
  exit 1
fi
printf '%s' "$DIGEST" > "$RUNNER_TEMP/digest"
SH
printf '#!/bin/sh\nexit 0\n' > "$RUNNER_TEMP/sleep"
chmod 700 "$RUNNER_TEMP"/{skopeo,docker,sleep}
export DIGEST=sha256:$(printf 'd%.0s' {1..64})
bash scripts/publish-candidate
test "$(cat "$RUNNER_TEMP/pull")" = "$REPOSITORY@$DIGEST"
test "$(cat "$GITHUB_STEP_SUMMARY")" = "$REPOSITORY@$DIGEST"
export DIGEST=invalid
if bash scripts/publish-candidate; then exit 1; fi
test "$(wc -l < "$GITHUB_STEP_SUMMARY")" -eq 1
