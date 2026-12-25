#!/usr/bin/env bash
# Check the exact UI statements over local sockets in disposable database containers.
set -euo pipefail
cd "$(dirname "$0")/../.."
prefix="mayyam-probes-$(openssl rand -hex 8)"
pg="$prefix-pg"
my="$prefix-my"
export POSTGRES_PASSWORD MYSQL_ROOT_PASSWORD
POSTGRES_PASSWORD=$(openssl rand -hex 24)
MYSQL_ROOT_PASSWORD=$(openssl rand -hex 24)
export MYSQL_PWD
MYSQL_PWD=$(openssl rand -hex 24)
trap 'docker rm -fv "$pg" "$my" >/dev/null 2>&1 || true' EXIT
docker run --rm --pull never --network none --tmpfs /var/lib/postgresql --name "$pg" \
  -e POSTGRES_PASSWORD -d postgres:18-bookworm -c shared_preload_libraries=pg_stat_statements >/dev/null
docker run --rm --pull never --network none --tmpfs /var/lib/mysql --name "$my" \
  -e MYSQL_ROOT_PASSWORD -e MYSQL_DATABASE=fixture -d mysql:8.0 --performance-schema=ON >/dev/null
for i in {1..75}; do
  if docker exec "$pg" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1 &&
    docker exec "$my" mysqladmin --protocol=tcp -h 127.0.0.1 ping >/dev/null 2>&1; then
    break
  fi
  sleep 1
done
probes() {
  python3 - "$1" <<'PY'
import json, sys
with open('frontend/src/pages/DatabaseProbes.json') as f:
    catalog = json.load(f)[sys.argv[1]]
assert len(catalog) == 6
for probe in catalog.values():
    sql = probe['sql']
    assert sql.startswith('SELECT ') and sql.count(';') == 1 and sql.endswith(';')
    print(sql)
PY
}
{
  echo 'CREATE EXTENSION pg_stat_statements; CREATE ROLE observer; GRANT pg_read_all_stats TO observer; SET ROLE observer;'
  echo "SET statement_timeout='5s'; BEGIN READ ONLY; SELECT 123;"
  probes postgres
  echo 'ROLLBACK;'
} | docker exec -i -u postgres "$pg" psql -Xq -v ON_ERROR_STOP=1 >/dev/null
{
  echo "CREATE USER 'observer'@'localhost' IDENTIFIED BY '$MYSQL_PWD';"
  echo "GRANT SELECT ON performance_schema.* TO 'observer'@'localhost';"
  echo "GRANT SELECT ON fixture.* TO 'observer'@'localhost';"
} | docker exec -i "$my" sh -c 'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot'
{
  echo 'SET SESSION max_execution_time=5000; START TRANSACTION READ ONLY; SELECT 123;'
  probes mysql
  echo 'ROLLBACK;'
} | docker exec -i -e MYSQL_PWD "$my" mysql -uobserver fixture >/dev/null
echo 'PASS all twelve read-only SQL probes on PostgreSQL and MySQL'
