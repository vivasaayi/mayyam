#!/usr/bin/env bash
# Ephemeral PostgreSQL only. No listener or database credentials on the host.
set -euo pipefail
cd "$(dirname "$0")"
name="mayyam-plans-$(openssl rand -hex 10)"
export POSTGRES_PASSWORD=$(openssl rand -hex 24)
docker run --pull never -d --rm --network none --tmpfs /var/lib/postgresql \
  --name "$name" -e POSTGRES_PASSWORD postgres:18-bookworm \
  -c shared_preload_libraries=pg_stat_statements >/dev/null
trap 'docker rm -fv "$name" >/dev/null' EXIT
for attempt in {1..50}; do
  docker exec "$name" pg_isready -h 127.0.0.1 -U postgres >/dev/null && break
  sleep 1
done
docker exec -i -u postgres "$name" psql -XqAt -v ON_ERROR_STOP=1 -d postgres >/dev/null <<'SQL'
CREATE EXTENSION pg_stat_statements;
CREATE TABLE people AS SELECT i AS id, i AS address FROM generate_series(1,10000) i;
CREATE TABLE secret AS TABLE people;
CREATE TABLE protected AS TABLE people;
ALTER TABLE protected ENABLE ROW LEVEL SECURITY;
CREATE UNIQUE INDEX ON people(id);
CREATE TABLE line_items(person_id int REFERENCES people(id));
INSERT INTO line_items SELECT id FROM people;
CREATE TABLE orders(customer_id int REFERENCES people(id));
CREATE INDEX ON orders(customer_id);
CREATE TABLE compound_keys (id int, code text, PRIMARY KEY(id,code));
CREATE TABLE child_keys (ref int, value text, FOREIGN KEY(ref,value) REFERENCES compound_keys(id,code));
CREATE INDEX ON child_keys(value,ref);
ANALYZE line_items;
GRANT SELECT ON people, protected TO pg_monitor;
ANALYZE people;
SELECT pg_stat_statements_reset();
SELECT id FROM public.people WHERE address = 4281;
SELECT address FROM public.people WHERE id = 4282;
SELECT id FROM public.secret WHERE address = 4283;
SELECT id FROM public.protected WHERE address = 4284;
SELECT id FROM public.people WHERE address = 4285 AND 'SENSITIVE_LITERAL' = 'TOKEN';
SELECT 'SENSITIVE_CONSTANT' FROM public.people WHERE address = 4286;
SELECT id FROM public.people WHERE address = 4281;
\watch interval=0.01 count=11
SELECT pg_stat_force_next_flush();
SQL
python3 -B - "$name" <<'PY'
import sys,re
import collect, diagnostics, plans
name = sys.argv[1]
def query(container, db, sql):
    assert container == name and db == 'postgres'
    assert not re.search(r'\bANALYZE\b',sql.upper())
    doc = collect.query(container, db, sql)
    for item in ('SENSITIVE_LITERAL','SENSITIVE_CONSTANT','4281;', '4282;'):
        assert item not in str(doc) and item not in sql
    return doc
checks = diagnostics.collect('vps-postgres-staging-postgres-1', ['postgres'],
                             lambda _, db, sql: query(name, db, sql))
results = plans.collect(name, ['postgres'], query, checks)
assert results
assert all(isinstance(v,str) for r in results for v in r.values())
assert any(r['fingerprint']=='PG01' and 'Aggregate' in r['plan'] for r in results)
eligible = [r for r in results if r['fingerprint'] != 'PG01' and r['plan']]
assert len(eligible)==2, results
assert any('Index Scan' in r['plan'] for r in eligible)
assert any('Seq Scan' in r['plan'] and 'B-tree candidate' in r['recommendation'] for r in eligible), eligible
assert all('people' in r['shape'] for r in eligible)
assert any('secret' in r['shape'] and not r['plan'] for r in results)
fk = [x for x in results if not x['fingerprint'] and 'foreign key' in x['recommendation']]
assert len(fk)==1 and 'line_items' in fk[0]['shape'] and 'person_id' in fk[0]['shape'], fk
print('PASS generic sequential and index scans, RLS and permission gates, PG01, restricted projection')
PY
