"""Read only PostgreSQL statistics and catalog metadata on the rootless VPS."""
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

CLUSTER = """
WITH clients AS MATERIALIZED (
 SELECT datid, state, xact_start, wait_event_type
 FROM pg_stat_activity
 WHERE backend_type='client backend' AND pid<>pg_backend_pid()
), db AS (
 SELECT d.datname AS name,pg_database_size(d.oid) AS bytes,
   (SELECT count(*) FROM clients WHERE datid=d.oid) AS connections,
   (SELECT count(*) FROM clients WHERE datid=d.oid AND state='active') AS active,
   (SELECT count(*) FROM clients WHERE datid=d.oid AND wait_event_type='Lock') AS waiting,
   s.deadlocks,s.xact_commit AS commits,s.xact_rollback AS rollbacks,s.temp_bytes,
   round(100.0*s.blks_hit/nullif(s.blks_hit+s.blks_read,0),2) AS cache
 FROM pg_database d JOIN pg_stat_database s ON s.datid=d.oid
 WHERE NOT d.datistemplate AND d.datallowconn
)
SELECT json_build_object(
 'version',current_setting('server_version'),
 'uptime',floor(extract(epoch FROM now()-pg_postmaster_start_time())),
 'capacity',current_setting('max_connections')::int,
 'connections',count(*),'active',count(*) FILTER(WHERE state='active'),
 'waiting',count(*) FILTER(WHERE wait_event_type='Lock'),
 'ungranted',(SELECT count(*) FROM pg_locks WHERE NOT granted),
 'idle_tx',count(*) FILTER(WHERE state LIKE 'idle in transaction%'),
 'oldest',greatest(0,floor(extract(epoch FROM now()-min(xact_start)))),
 'bytes',(SELECT sum(bytes) FROM db),
 'recovery',pg_is_in_recovery(),
 'replicas',(SELECT count(*) FROM pg_stat_replication WHERE state='streaming'),
 'archive_mode',current_setting('archive_mode'),
 'archived',(SELECT archived_count FROM pg_stat_archiver),
 'failed',(SELECT failed_count FROM pg_stat_archiver),
 'last_archived',(SELECT floor(extract(epoch FROM last_archived_time)) FROM pg_stat_archiver),
 'last_failed',(SELECT floor(extract(epoch FROM last_failed_time)) FROM pg_stat_archiver),
 'databases',(SELECT json_agg(db ORDER BY name) FROM db)
) FROM clients WHERE current_user='pg_monitor' AND current_setting('transaction_read_only')='on'
HAVING current_user='pg_monitor' AND current_setting('transaction_read_only')='on';
"""

CATALOG = """
WITH t AS (
 SELECT schemaname,relname,n_live_tup,pg_total_relation_size(relid) AS bytes,n_dead_tup
 FROM pg_stat_user_tables ORDER BY bytes DESC,schemaname,relname LIMIT 201
), i AS (
 SELECT schemaname,relname,indexrelname,pg_relation_size(indexrelid) AS bytes,indisvalid
 FROM pg_stat_user_indexes JOIN pg_index USING(indexrelid)
 ORDER BY bytes DESC,schemaname,indexrelname LIMIT 401
), fk AS (
 SELECT n.nspname AS src,a.relname AS tbl,m.nspname AS dst,b.relname AS ref
 FROM pg_constraint c JOIN pg_class a ON a.oid=c.conrelid
 JOIN pg_namespace n ON n.oid=a.relnamespace JOIN pg_class b ON b.oid=c.confrelid
 JOIN pg_namespace m ON m.oid=b.relnamespace
 WHERE c.contype='f' ORDER BY 1,2,3,4 LIMIT 201
), ns AS (
 SELECT nspname FROM pg_namespace WHERE nspname !~ '^pg_' AND nspname<>'information_schema'
 ORDER BY 1 LIMIT 201
), ext AS (SELECT extname,extversion FROM pg_extension ORDER BY 1 LIMIT 101)
SELECT json_build_object(
 'schemas',ARRAY(SELECT nspname FROM ns LIMIT 200),
 'extensions',ARRAY(SELECT json_build_array(extname,extversion) FROM ext LIMIT 100),
 'tables',ARRAY(SELECT json_build_array(schemaname,relname,n_live_tup,bytes,n_dead_tup) FROM t LIMIT 200),
 'indexes',ARRAY(SELECT json_build_array(schemaname,relname,indexrelname,bytes,indisvalid) FROM i LIMIT 400),
 'foreign_keys',ARRAY(SELECT json_build_array(src,tbl,dst,ref) FROM fk LIMIT 200),
 'truncated',(SELECT count(*)>200 FROM t) OR (SELECT count(*)>400 FROM i)
 OR (SELECT count(*)>200 FROM fk) OR (SELECT count(*)>200 FROM ns) OR (SELECT count(*)>100 FROM ext)
) WHERE current_user='pg_monitor' AND current_setting('transaction_read_only')='on';
"""

OPTIONS = ('PGOPTIONS=-c role=pg_monitor -c default_transaction_read_only=on '
           '-c search_path=pg_catalog -c statement_timeout=4000 -c lock_timeout=500 '
           '-c application_name=mayyam_inventory')
FAILURES = (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError, IndexError)


def safe_name(name):
    return bool(re.fullmatch(r'[A-Za-z0-9_][A-Za-z0-9_.-]{0,62}', name))


def query(container, db, sql):
    if not safe_name(db):
        raise ValueError("Unsupported catalog name")
    result = subprocess.run(['docker','exec','-i','-u','postgres','-e',OPTIONS,container,
                             'psql','-XqAt','-w','-v','ON_ERROR_STOP=1','-d',db],
                            input=sql.encode(), capture_output=True, timeout=8, check=True)
    return json.loads(result.stdout)


def backup_summary(stanzas):
    if len(stanzas) != 1:
        raise ValueError("Unexpected stanza count")
    stanza, = stanzas
    items = sorted(stanza['backup'], key=lambda b: b['timestamp']['stop'])
    valid = [b for b in items if b.get('error') is False]
    full = [b for b in valid if b['type']=='full']
    return dict(ok=bool(full and stanza['status']['code']==0 and not items[-1]['error']),
                last=valid[-1]['timestamp']['stop'] if valid else None,
                full=full[-1]['timestamp']['stop'] if full else None,
                kind=valid[-1]['type'] if valid else None, count=len(valid))


def history(old, site, point):
    prev = old.get('history', []) if old.get('site') == site else []
    return [p for p in prev if point[0]-604800 < p[0] < point[0]][-2015:] + [point]


def collect(site, previous):
    if site not in ('production','staging'):
        raise ValueError("Invalid site")
    container = 'vps-postgres-'+site+'-postgres-1'
    start = time.monotonic()
    result = query(container,'postgres',CLUSTER)
    now = int(time.time())
    result.update(site=site,schema=1,captured=now,backup=None)
    try:
        raw = subprocess.check_output(['docker','exec','-u','postgres',container,
                                       'pgbackrest','info','--output=json'],
                                      timeout=15,stderr=subprocess.DEVNULL)
        result['backup'] = backup_summary(json.loads(raw))
    except FAILURES:
        pass
    for n,db in enumerate(result['databases']):
        db['details'] = None
        if n < 24 and time.monotonic()-start < 65:
            try:
                db['details'] = query(container, db['name'], CATALOG)
            except FAILURES:
                pass
    point = [now] + [result[k] for k in ('connections','waiting','bytes','active')]
    result['history'] = history(previous,site,point)
    if time.monotonic()-start < 60:
        from diagnostics import collect as diagnose
        from insights import investigate
        checks = diagnose(container, [db['name'] for db in result['databases']], query)
        try:
            result['diagnostics'] = investigate(checks, previous, site, now)
        except FAILURES:
            # Preserve inventory and raw metadata when a counter cannot be interpreted.
            result['diagnostics'] = dict(checks=checks, fingerprints=[], reports=[])
        from correlation import correlate
        from plans import collect as plan_reviews
        try:
            correlate(result, previous)
        except FAILURES:
            result['diagnostics']['host'] = []
        result['diagnostics']['plans'] = []
        if time.monotonic()-start < 60:
            try:
                result['diagnostics']['plans'] = plan_reviews(
                    container, [db['name'] for db in result['databases']], query, checks)
            except FAILURES:
                pass
    return result


def publish(directory, result):
    payload = json.dumps(result,allow_nan=False,separators=(',',':')).encode()
    if len(payload)>2097152 and 'diagnostics' in result:
        result.pop('diagnostics')
        payload = json.dumps(result,allow_nan=False,separators=(',',':')).encode()
    if len(payload)>2097152:
        raise ValueError('Sample too large')
    directory.mkdir(exist_ok=True,mode=0o755)
    directory.chmod(0o755)  # outside the mount, parent is 0700
    with tempfile.NamedTemporaryFile(dir=directory,delete=False) as f:
        try:
            f.write(payload)
            f.flush()
            os.fchmod(f.fileno(),0o644)
            os.replace(f.name,directory/'snapshot.json')
        finally:
            Path(f.name).unlink(missing_ok=True)


if __name__ == '__main__':
    # -I excludes the root-owned installation directory.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    site = sys.argv[1]
    view = Path(os.environ['STATE_DIRECTORY'])/'view'
    try:
        previous = json.loads((view/'snapshot.json').read_bytes())
    except FileNotFoundError:
        previous = {}
    publish(view,collect(site,previous))
