#!/usr/bin/env bash
set -euo pipefail

echo "Starting integration tests using docker-compose.local.yml"

# Keep helper scripts on the same stack and isolate its disposable volumes.
export COMPOSE_FILE=docker-compose.local.yml
export COMPOSE_PROJECT_NAME="mayyam-integration-$$"
export MAYYAM_TEST_CONFIG
MAYYAM_TEST_CONFIG=$(mktemp)

cleanup() {
    local status=$?
    docker compose logs --no-color > docker-compose.integration.log || true
    docker compose --profile test down --volumes --rmi local --remove-orphans || status=1
    rm -f "$MAYYAM_TEST_CONFIG"
    exit "$status"
}
trap cleanup EXIT
bash scripts/compose-config.sh > "$MAYYAM_TEST_CONFIG"
rm -f backend/test-results/junit.xml

# Build and start testing dependencies
docker compose up --build -d postgres mysql zookeeper kafka localstack backend

echo "Waiting for services to be ready (postgres, mysql, kafka, localstack)"
./scripts/wait-for-services.sh
# Wait for DB-specific readiness (try to run a test query)
./scripts/wait-for-db.sh

echo "Bootstrapping Localstack resources"
./scripts/bootstrap-localstack.sh

# Seed database if test data exists
if [ -f backend/test_data/seed.sql ]; then
	./scripts/seed-db.sh backend/test_data/seed.sql
fi

echo "Running integration-tests container"
# Run the integration-tests container and *capture* its exit code.
RC=0
docker compose run --rm integration-tests || RC=$?

echo "Integration tests finished with return code: $RC"

# If junit results exist, print a short summary
if [ -f backend/test-results/junit.xml ]; then
	echo "Found junit report at backend/test-results/junit.xml"
	chmod +r backend/test-results/junit.xml || true
	echo "Summarizing junit results:"
	./scripts/parse-junit.sh backend/test-results/junit.xml || RC=1
else
	echo "No junit xml found at backend/test-results/junit.xml" >&2
	if [ "$RC" -eq 0 ]; then RC=1; fi
fi

exit $RC
