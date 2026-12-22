#!/usr/bin/env bash
set -euo pipefail
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/gh" <<'SH'
#!/bin/sh
[ "$1" = api ] && [ "$2" = users/vivasaayi/packages/container/private-mayyam ] || exit 2
case "$STUB" in
  404|403) exit 1 ;;
  *) printf '%s\n' "$STUB" ;;
esac
SH
chmod 700 "$tmp/gh"
export PATH="$tmp:$PATH" REPOSITORY=ghcr.io/vivasaayi/private-mayyam
for visibility in public internal 403 404 ''; do
  if STUB="$visibility" bash scripts/require-private-package; then exit 1; fi
done
STUB=private bash scripts/require-private-package
for repo in ghcr.io/vivasaayi/mayyam ghcr.io/other/name ghcr.io/vivasaayi/; do
  if STUB=private REPOSITORY="$repo" bash scripts/require-private-package; then exit 1; fi
done
