#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
MAYYAM_TAILNET_IP=100.64.0.10 MAYYAM_TAILNET_BACKEND_IMAGE=local-test MAYYAM_TAILNET_DB_PASSWORD=test \
  docker compose -p mayyam-tailnet-config-check -f "$root/docker-compose.tailnet.yml" config --format json |
  python3 -c '
import json, sys
s = json.load(sys.stdin)["services"]
assert not s["postgres"].get("ports") and not s["backend"].get("ports")
ports = s["web"]["ports"]
assert len(ports) == 1 and ports[0]["host_ip"] == "100.64.0.10" and ports[0]["published"] == "18765"
assert s["postgres"]["restart"] == s["backend"]["restart"] == s["web"]["restart"] == "unless-stopped"
print("Tailnet port and private services verified")
'
