#!/usr/bin/env bash
# Integration test with disposable local containers. No live targets or host ports.
set -euo pipefail
cd "$(dirname "$0")"
suffix="test-$(openssl rand -hex 8)"
p="vps-postgres-$suffix-postgres-1"
m="vps-mysql-$suffix-mysql-1"
trap 'docker rm -fv "$p" "$m" >/dev/null 2>&1 || true' EXIT
export POSTGRES_PASSWORD=$(openssl rand -hex 28)
export MYSQL_ROOT_PASSWORD=$(openssl rand -hex 28)
docker run --pull never -d --rm --name "$p" --network none --tmpfs /var/lib/postgresql -e POSTGRES_PASSWORD postgres:18-bookworm -c shared_preload_libraries=pg_stat_statements >/dev/null
docker run --pull never -d --rm --name "$m" --network none --tmpfs /var/lib/mysql --tmpfs /run/secrets -e MYSQL_ROOT_PASSWORD mysql:8.0 --performance-schema=ON >/dev/null
for n in {1..60}; do
  docker exec "$p" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1 && break
  sleep 1
done
docker exec -i -u postgres "$p" psql -Xq -v ON_ERROR_STOP=1 >/dev/null <<'SQL'
CREATE EXTENSION pg_stat_statements;
CREATE TABLE fixture AS SELECT generate_series(1,1000) n;
CREATE INDEX fixture_n ON fixture(n);
SELECT 'CONFIDENTIAL_PG', COUNT(*) FROM fixture;
SQL
my() {
  docker exec -i "$m" sh -ec 'export MYSQL_PWD="$MYSQL_ROOT_PASSWORD"; exec mysql --protocol=socket -uroot -NB'
}
for n in {1..80}; do
  docker exec "$m" sh -c 'test "$(cat /proc/1/comm)" = mysqld' && echo 'SELECT 1'|my >/dev/null 2>&1 && break
  sleep 1
done
monitor=$(openssl rand -hex 28)
printf '[client]\nuser=monitor\npassword=%s\n' "$monitor" |
  docker exec -i "$m" sh -ec 'umask 077; cat >/run/secrets/mayyam-monitor.cnf'
my >/dev/null <<SQL
CREATE DATABASE fixture;
CREATE TABLE fixture.test (id int primary key,n int,KEY(n));
INSERT INTO fixture.test VALUES(1,10);
SELECT 'CONFIDENTIAL_MY', COUNT(*) FROM fixture.test;
CREATE USER 'monitor'@'localhost' IDENTIFIED BY '$monitor';
GRANT SHOW VIEW ON fixture.* TO 'monitor'@'localhost';
SQL
for table in setup_consumers global_status data_lock_waits metadata_locks events_statements_summary_by_digest table_io_waits_summary_by_table table_io_waits_summary_by_index_usage events_waits_summary_global_by_event_name; do
  echo "GRANT SELECT ON performance_schema.$table TO 'monitor'@'localhost';" | my
done
# Hold a real row lock inside this disposable database for the blocker investigation.
pg() { docker exec -u postgres "$p" psql -XqAt -v ON_ERROR_STOP=1 -c "$1"; }
docker exec -d -u postgres "$p" psql -Xq -v ON_ERROR_STOP=1 -c \
  'BEGIN; UPDATE fixture SET n=0 WHERE n=1; SELECT pg_sleep(50); ROLLBACK;'
for n in {1..40}; do
  [[ "$(pg "SELECT count(*) FROM pg_locks WHERE relation='fixture'::regclass AND granted")" == 1 ]] && break
  sleep .1
done
docker exec -d -u postgres "$p" psql -Xq -v ON_ERROR_STOP=1 -c 'UPDATE fixture SET n=2 WHERE n=1'
for n in {1..40}; do
  [[ "$(pg "SELECT count(*) FROM pg_locks WHERE locktype='transactionid' AND NOT granted")" == 1 ]] && break
  sleep .1
done
MAYYAM_MYSQL_MONITOR=1 python3 -B - "$suffix" <<'PY'
import json
import sys
from unittest.mock import patch
import collect
import diagnostics

suffix = sys.argv[1]
# Redirect Docker calls only to this test's fresh, isolated pair.
expected = {'vps-postgres-staging-postgres-1', 'vps-mysql-staging-mysql-1'}
run = diagnostics.subprocess.run
def test_container(args, **kwargs):
    if args[:2] != ['docker','exec'] or len(expected.intersection(args)) != 1:
        raise ValueError('Unexpected integration-test target')
    return run([v.replace('staging', suffix) if v in expected else v for v in args], **kwargs)
with patch('subprocess.run', test_container):
    snapshot = collect.collect('staging', {})
doc = snapshot['diagnostics']
results = doc['checks']
assert len(results) == 25
bad = [x['id'] for x in results if x['status'] != 'ok']
assert not bad, bad
assert 'CONFIDENTIAL' not in json.dumps(snapshot)
rows = {item['id']:item['rows'] for item in results}
assert rows['PG12'][0]['fingerprint'] and rows['PG12'][0]['stats_since']
assert rows['MY05'][0]['digest'] and rows['MY05'][0]['first_seen']
assert rows['PG07'][0]['relname'] == 'fixture'
assert rows['PG03'][0]['blocker'] != rows['PG03'][0]['waiter']
assert {x['engine'] for x in doc['fingerprints']} == {'PostgreSQL','MySQL'}
assert any(x['source'] == 'PG03' and rows['PG03'][0]['blocker'] in x['evidence'] for x in doc['reports'])
assert rows['MY10'][0]['table_name'] == 'test'
print('PASS PG01–PG13 under pg_monitor and MY01–MY12 under restricted monitor')
PY
