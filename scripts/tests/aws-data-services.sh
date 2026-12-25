#!/usr/bin/env bash
# Exercise the actual repository SQL against an isolated, disposable database.
set -euo pipefail
cd "$(dirname "$0")/../../backend"
name="mayyam-data-test-$(openssl rand -hex 8)"
export POSTGRES_PASSWORD="$(openssl rand -hex 24)"
docker run --rm --pull never --network none --tmpfs /var/lib/postgresql -e POSTGRES_PASSWORD -d --name "$name" postgres:18-bookworm >/dev/null
trap 'docker rm -fv "$name" >/dev/null 2>&1 || true' EXIT
for i in {1..40}; do
  docker exec "$name" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1 && break
  sleep 1
done
{
  cat migrations/003_aws_resources_table.sql migrations/024_data_service_history.sql
  cat <<'SQL'
INSERT INTO aws_resources (id,account_id,region,resource_type,resource_id,arn,created_at,updated_at,last_refreshed)
SELECT lpad(i::text,32,'0')::uuid,CASE WHEN i=4 THEN 'b' ELSE 'a' END,
       CASE WHEN i=5 THEN 'east' ELSE 'west' END,
       CASE WHEN i=6 THEN 'EC2Instance' ELSE 'S3Bucket' END,'bucket','arn',now(),now(),
       now()-CASE WHEN i=1 THEN interval '1 day' ELSE interval '0' END
FROM generate_series(1,6) i;
PREPARE page(uuid,bigint) AS
SQL
  cat src/repositories/aws_data_services.sql
  echo "EXECUTE page(NULL,2); EXECUTE page('00000000-0000-0000-0000-000000000004',2);"
} | docker exec -i -u postgres "$name" psql -XqAt -v ON_ERROR_STOP=1 |
    cut -d'|' -f1 | python3 -c 'import sys,uuid; assert [uuid.UUID(line.strip()).int for line in sys.stdin]==[3,4,5]'
echo "PASS per-account and region isolation, latest sync, tie break and cursor"
