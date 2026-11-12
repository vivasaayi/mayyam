#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)"
export MAYYAM_E2E_BASE_IMAGE=mayyam-e2e-configuration-test:local
docker compose -p mayyam-e2e-configuration-test \
  -f "$root/docker-compose.local.yml" -f "$root/docker-compose.e2e.yml" \
  config --format json | python3 -c '
import json, sys
config = json.load(sys.stdin)
services = config["services"]
for name, service in services.items():
    assert not service.get("container_name"), f"{name} must not have a global container name"
    assert service.get("network_mode") != "host", f"{name} must not use host networking"
for name in ("postgres", "postgres-inventory", "mysql", "zookeeper", "kafka", "localstack"):
    assert not services[name].get("ports"), f"{name} must not publish host ports"
for name in ("backend", "frontend"):
    ports = services[name]["ports"]
    assert len(ports) == 1 and ports[0].get("host_ip") == "127.0.0.1", f"{name} must bind loopback only"
    assert not ports[0].get("published"), f"{name} must use an automatically assigned port"
for name, volume in config["volumes"].items():
    assert volume["name"].startswith("mayyam-e2e-configuration-test_"), f"{name} is not project-scoped"
print("Compose port and volume isolation verified")
'
