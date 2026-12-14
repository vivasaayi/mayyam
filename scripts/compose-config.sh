#!/usr/bin/env bash
set -euo pipefail

# The server's health check and provider clients read the named connections
# in config.yml independently of the primary DATABASE_URL.
sed -e '/^  postgres:/,/^  mysql:/s/host: localhost$/host: postgres/' \
    -e '/^  mysql:/,/^  redis:/s/host: localhost$/host: mysql/' \
    -e 's/localhost:9092/kafka:29092/g' backend/config.yml
