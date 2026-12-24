"""Version 1 diagnostic library. Only fixed, reviewed SQL is sent to local engines."""
import json
import os
from pathlib import Path
import re
import subprocess
import time

CATALOG = {'PG06', 'PG07', 'PG08'}
DIGESTS = {'MY05', 'MY06', 'MY07', 'MY12'}
FAILURES = (OSError, ValueError, subprocess.SubprocessError)


def pack():
    statements = {}
    for filename in ('postgresql.sql', 'postgresql-statements.sql', 'mysql.sql'):
        source = Path(__file__).with_name(filename).read_text(encoding='utf-8')
        for key, title, sql in re.findall(r'^-- ((?:PG|MY)\d\d) (.+)\n(SELECT [^;]+);', source, re.M):
            statements[key] = (title, sql)
    return statements


def postgres(query, container, db, sql):
    # Neither identifiers nor values from a snapshot are interpolated into SQL.
    return query(container, db, f"""
        SELECT coalesce(json_agg(sample),'[]') FROM ({sql}) AS sample
        HAVING current_user='pg_monitor' AND current_setting('transaction_read_only')='on';
    """)


def mysql(site, sql):
    # Use a local socket and a dedicated monitoring account. Mount its owner-only
    # client option file inside this site's MySQL container. No password in argv.
    args = ['docker', 'exec', '-i', f'vps-mysql-{site}-mysql-1', 'mysql',
            '--defaults-extra-file=/run/secrets/mayyam-monitor.cnf',
            '--protocol=SOCKET', '--connect-timeout=2', '--batch', '--default-character-set=utf8mb4']
    statement = ("SET SESSION MAX_EXECUTION_TIME=4000, lock_wait_timeout=1, time_zone='+00:00';"
                 f"START TRANSACTION READ ONLY; {sql}; ROLLBACK;")
    result = subprocess.run(args, input=statement.encode(), capture_output=True, timeout=7, check=True)
    # Batch mode escapes tabs/newlines in identifier values. Preserve those escapes.
    lines = result.stdout.decode().rstrip('\n').split('\n')
    if not lines[0]:  # mysql emits no heading when no rows match
        return []
    keys = lines[0].lower().split('\t')
    rows = []
    for line in lines[1:]:
        fields = line.split('\t')
        if len(fields) != len(keys):
            raise ValueError('Malformed monitor response')
        rows.append(dict(zip(keys, (None if f == 'NULL' else f for f in fields))))
    return rows


def stringify(value):
    if value is None:
        return '—'
    if isinstance(value, bool):
        return str(value).lower()
    return str(value)


def collect(container, databases, query):
    match = re.fullmatch(r'vps-postgres-(staging|production)-postgres-1', container)
    if not match:
        raise ValueError('Invalid site')
    site = match.group(1)
    configured = os.environ.get('MAYYAM_MYSQL_MONITOR') == '1'
    deadline = time.monotonic() + 15
    results = []
    remaining = 400 * 1024  # reserve room for repeated titles, SQL and status fields
    pg_info, my_info = {}, {}
    # Prioritize cluster and fingerprint evidence over per-catalog size scans.
    statements = pack()
    for key in sorted(statements, key=lambda k: (k in CATALOG, k.startswith('MY'), k)):
        title, sql = statements[key]
        is_mysql = key.startswith('MY')
        scopes = databases[:24] if key in CATALOG else ['mysql' if is_mysql else 'cluster']
        for scope in scopes:
            item = dict(id=key, title=title, sql=sql, scope=scope, status='unavailable', rows=[])
            results.append(item)
            if is_mysql and not configured:
                item['status'] = 'unconfigured'
                continue
            if time.monotonic() >= deadline or remaining < 1024:
                continue
            if key in ('PG12', 'PG13') and (
                not pg_info.get('installed') or not pg_info.get('preload')
                or pg_info.get('query_ids') == 'off' or pg_info.get('tracking') == 'none'
            ):
                continue
            if is_mysql and key != 'MY01' and my_info.get('enabled') != '1':
                continue
            if key in DIGESTS and my_info.get('digest_enabled') != 'YES':
                continue
            try:
                if is_mysql:
                    rows = mysql(site, sql)
                else:
                    rows = postgres(query, container, scope if key in CATALOG else 'postgres', sql)
            except FAILURES:
                continue
            if key == 'PG11' and rows:
                pg_info = rows[0]
            if key == 'MY01' and rows:
                my_info = rows[0]
            data = [{k: stringify(v) for k, v in row.items()} for row in rows]
            size = len(json.dumps(data))
            if len(rows) <= 50 and size <= remaining:
                item.update(rows=data, status='ok')
                remaining -= size
    return results
