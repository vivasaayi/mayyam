"""Bounded estimates for a strict PostgreSQL subset. Workload text stays in PostgreSQL."""
import re
import subprocess
import time

from diagnostics import pack

# The only identifiers allowed out of the statement store are those matching
# this complete, schema-qualified grammar. Strip no comments or string literals.
# Unsupported forms get a fixed operation class and counter evidence only.
SHAPES = r"""
WITH leaders AS MATERIALIZED (
 SELECT s.dbid, s.userid, s.toplevel, s.queryid, d.datname,
        CASE WHEN octet_length(s.query)<=2048 THEN s.query END AS stmt
 FROM public.pg_stat_statements(true) s JOIN pg_database d ON d.oid=s.dbid
 WHERE s.queryid IS NOT NULL ORDER BY s.total_exec_time DESC LIMIT 50
)
SELECT coalesce(json_agg(json_build_object(
 'dbid',dbid,'userid',userid,'toplevel',toplevel,'fingerprint',queryid::text,'db',datname,
 'op',coalesce(upper((regexp_match(stmt COLLATE "C",
    '^\s*(select|update|delete|insert|with|merge)\M','i'))[1]),'Other'),
 'parts',regexp_match(lower(stmt COLLATE "C"),
    '^\s*select\s+([a-z_][a-z_0-9]{0,62})\s+from\s+([a-z_][a-z_0-9]{0,62})\.([a-z_][a-z_0-9]{0,62})\s+where\s+([a-z_][a-z_0-9]{0,62})\s*=\s*\$1\s*;?\s*$')
)), '[]') FROM leaders
HAVING current_user='pg_monitor' AND current_setting('transaction_read_only')='on';
"""

# Avoid assuming that an unqualified statement refers to a particular schema.
# Give independent table-level evidence even when no shapes are supported.
CATALOG = """
WITH missing AS (
 SELECT t.schemaname, t.relname, t.seq_scan, t.seq_tup_read, t.idx_scan,
   t.n_live_tup, (SELECT string_agg(quote_ident(a.attname),', ' ORDER BY k.pos)
                  FROM unnest(f.conkey) WITH ORDINALITY k(num,pos)
                  JOIN pg_attribute a ON a.attrelid=f.conrelid AND a.attnum=k.num) AS fk
 FROM pg_constraint f JOIN pg_stat_user_tables t ON t.relid=f.conrelid
 JOIN pg_class c ON c.oid=f.conrelid
 WHERE f.contype='f' AND c.relkind='r' AND NOT c.relispartition
 AND cardinality(f.conkey) BETWEEN 1 AND 8
 AND NOT EXISTS (
   SELECT FROM pg_index i WHERE i.indrelid=t.relid AND i.indisvalid AND i.indpred IS NULL
     AND i.indnkeyatts>=cardinality(f.conkey)
     AND i.indkey[0:cardinality(f.conkey)-1] @> f.conkey)
 ORDER BY t.n_live_tup DESC LIMIT 3
), scans AS (
 SELECT t.schemaname, t.relname, t.seq_scan, t.seq_tup_read, t.idx_scan, t.n_live_tup, NULL::text AS fk
 FROM pg_stat_user_tables t JOIN pg_class c ON t.relid=c.oid
 WHERE c.relkind='r' AND t.seq_scan>=10 AND t.seq_tup_read>=100000
 ORDER BY t.seq_tup_read DESC LIMIT 3
)
SELECT coalesce(json_agg(s),'[]') FROM (
 SELECT * FROM missing UNION SELECT * FROM scans
) s;
"""
FAILURES = (KeyError, IndexError, TypeError, ValueError, OSError, subprocess.SubprocessError)


def explain_sql(parts):
    """Generate one fresh parameterized statement. Never interpolate a statement sample."""
    column, schema, table, predicate = parts
    if not all(re.fullmatch(r'[a-z_][a-z_0-9]{0,62}', name) for name in parts):
        raise ValueError('Unsupported identifier')
    if schema.startswith('pg_') or schema == 'information_schema':
        raise ValueError('Unsupported schema')
    target = f'"{schema}"."{table}"'
    # Lock before validating to exclude concurrent replacement. Keep permissions,
    # operators, access methods and planner expressions within built-in facilities.
    # 403 is the built-in B-tree AM, OIDs >=16384 can be user-defined.
    # Only bool, integer, text/varchar, date/timestamps, numeric and UUID
    # columns are supported. psql only submits EXPLAIN after the catalog check returns a true boolean.
    return f"""
BEGIN READ ONLY;
SET LOCAL statement_timeout=1000;
SELECT EXISTS (
 SELECT FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace
 WHERE n.nspname='{schema}' AND c.relname='{table}' AND c.relkind='r'
 AND has_schema_privilege(current_user,n.oid,'USAGE')
 AND has_table_privilege(current_user,c.oid,'SELECT')
 AND current_user='pg_monitor'
) AS readable \\gset
\\if :readable
LOCK TABLE ONLY {target} IN ACCESS SHARE MODE;
SELECT EXISTS (
 SELECT 1 FROM pg_class c JOIN pg_am am ON am.oid=c.relam
 WHERE c.oid='{target}'::regclass AND c.relkind='r' AND am.amname='heap'
 AND NOT (c.relrowsecurity OR c.relhassubclass OR c.relhasrules OR c.relispartition)
 AND has_table_privilege(current_user,c.oid,'SELECT')
 AND current_user='pg_monitor' AND current_setting('transaction_read_only')='on'
 AND NOT EXISTS (SELECT FROM pg_constraint WHERE conrelid=c.oid AND contype='c')
 AND NOT EXISTS (SELECT FROM pg_statistic_ext WHERE stxrelid=c.oid AND stxexprs IS NOT NULL)
 AND NOT EXISTS (
   SELECT FROM pg_index i JOIN pg_class idx ON i.indexrelid=idx.oid
   WHERE i.indrelid=c.oid AND (i.indpred IS NOT NULL OR i.indexprs IS NOT NULL
       OR idx.relam<>403 OR EXISTS (SELECT FROM unnest(i.indclass) op WHERE op>=16384)
       OR EXISTS (SELECT FROM unnest(i.indcollation) col WHERE col>=16384)))
 AND EXISTS (SELECT FROM pg_attribute WHERE attrelid=c.oid AND attname='{column}' AND attnum>0)
 AND EXISTS (SELECT FROM pg_attribute WHERE attrelid=c.oid AND attname='{predicate}' AND attnum>0)
 AND NOT EXISTS (
   SELECT FROM pg_attribute WHERE attrelid=c.oid AND attnum>0 AND NOT attisdropped
   AND (attgenerated<>'' OR attcollation>=16384 OR atttypid NOT IN
    (16,20,21,23,25,1043,1082,1114,1184,1700,2950)))
) AS eligible \\gset
\\if :eligible
EXPLAIN (GENERIC_PLAN, FORMAT JSON)
SELECT "{column}" FROM {target} WHERE "{predicate}"=$1;
\\else
SELECT '[]'::json;
\\endif
\\else
SELECT '[]'::json;
\\endif
ROLLBACK;
"""


def render(raw):
    if not raw:
        return ''
    lines = []

    def visit(node, depth):
        if len(lines) == 20 or depth >= 8:
            return
        kind = node['Node Type']
        if not re.fullmatch('[A-Za-z ]{1,48}', kind):
            return
        metrics = []
        if 'Plan Rows' in node:
            metrics.append(f"{int(node['Plan Rows'])} rows")
        if 'Total Cost' in node:
            metrics.append(f"cost {float(node['Total Cost']):g}")
        lines.append('  '*depth + ' · '.join([kind] + metrics))
        for child in node.get('Plans', []):
            visit(child, depth+1)

    visit(raw[0]['Plan'], 0)
    return '\n'.join(lines)


def advise(stats, predicate, plan):
    if stats['indexed'] or 'Index' in plan:
        return 'An index path exists. Compare row estimates and actual selectivity before adding another.'
    if 'Seq Scan' in plan and stats['seq_scan'] >= 10 and stats['seq_tup_read'] >= 100000:
        return (f'B-tree candidate on "{predicate}". Validate selectivity, write overhead and '
                'storage cost on a representative copy before any change.')
    return 'Insufficient scan evidence for a new index. Review selectivity and statistics freshness.'


def counter_evidence(row):
    reads = int(row['shared_blks_read'])
    hits = int(row['shared_blks_hit'])
    calls = int(row['calls'])
    return (f"DB {row['dbid']} · role {row['userid']} · top {row['toplevel']} · "
            f"{calls} calls · {float(row['mean_ms']):.2f} ms/call · {row['rows']} rows · "
            f"{reads} shared blocks read, {hits} hits · {row['temp_blks_written']} temp blocks written "
            f"· {row['wal_bytes']} WAL bytes since {row['stats_since']}")


def collect(container, databases, query, checks):
    deadline = time.monotonic()+7
    results = []

    def lookup(db, sql):
        if time.monotonic() >= deadline:
            return []
        try:
            return query(container, db, sql)
        except FAILURES:
            return []

    # Keep a known safe example visible even if no workload is eligible.
    diagnostic = render(lookup('postgres', 'EXPLAIN (FORMAT JSON) '+pack()['PG01'][1]+';'))
    if diagnostic:
        results.append(dict(scope='postgres', fingerprint='PG01', shape='Connection headroom',
                            plan=diagnostic, recommendation='',
                            evidence='Fixed diagnostic PG01. Estimated plan, separate from workload queries.'))

    leaders = next((c['rows'] for c in checks if c['id']=='PG12'), [])
    shapes = lookup('postgres', SHAPES) if leaders else []
    by_id = {(str(s['dbid']), str(s['userid']), str(s['toplevel']).lower(), s['fingerprint']):s
             for s in shapes}
    attempts = 0
    for row in leaders[:50]:
        item = by_id.get(tuple(row[key] for key in ('dbid','userid','toplevel','fingerprint')))
        if not item or item['db'] not in databases:
            continue
        entry = dict(scope=item['db'], fingerprint=row['fingerprint'], shape=item['op'],
                     evidence=counter_evidence(row), recommendation='', plan='')
        results.append(entry)
        if not item['parts']:
            entry['recommendation'] = 'Shape outside the safe planning subset. Review the fingerprint in its source database.'
            continue
        try:
            sql = explain_sql(item['parts'])
        except ValueError:
            entry['recommendation'] = 'System relations and unsupported identifiers are excluded.'
            continue
        column, schema, table, predicate = item['parts']
        entry['shape'] = f'SELECT "{column}" FROM "{schema}"."{table}" WHERE "{predicate}" = $1'
        if attempts >= 6 or time.monotonic() >= deadline:
            entry['recommendation'] = 'Planning budget reached.'
            continue
        attempts += 1
        entry['plan'] = render(lookup(item['db'], sql))
        if not entry['plan']:
            entry['recommendation'] = 'Estimate unavailable. Verify monitor permissions and table eligibility.'
            continue
        entry['evidence'] += ' · Generic estimate under pg_monitor, no execution.'
        stats = lookup(item['db'], f"""
SELECT json_build_object('seq_scan',s.seq_scan,'seq_tup_read',s.seq_tup_read,
  'indexed', EXISTS(SELECT FROM pg_index i WHERE i.indrelid=s.relid AND i.indisvalid
                     AND i.indpred IS NULL AND i.indkey[0]=a.attnum))
FROM pg_stat_user_tables s JOIN pg_attribute a ON a.attrelid=s.relid
WHERE s.schemaname='{schema}' AND s.relname='{table}' AND a.attname='{predicate}';
""")
        if stats:
            entry['recommendation'] = advise(stats, predicate, entry['plan'])
            entry['evidence'] += f" Table totals: {stats['seq_scan']} scans, {stats['seq_tup_read']} tuples read."

    for db in databases[:24]:
        for row in lookup(db, CATALOG):
            shape = f"{row['schemaname']}.{row['relname']}"
            if row['fk']:
                shape += f" ({row['fk']})"
                recommendation = ('No valid full index begins with this foreign key. Test a B-tree '
                                  'for parent edits or deletes. Small tables may not benefit.')
            else:
                recommendation = ('Review frequently filtered columns and existing indexes. '
                                  'Scans can be efficient for large result sets.')
            results.append(dict(scope=db, fingerprint='', shape=shape, plan='',
                                evidence=f"Table totals: {row['seq_scan']} sequential scans, "
                                         f"{row['seq_tup_read']} tuples read, {row['idx_scan'] or 0} index scans, "
                                         f"{row['n_live_tup']} estimated live rows.",
                                recommendation=recommendation))
    # Keep actual estimates and actionable catalog findings above unplanned statement classes.
    return sorted(results, key=lambda r: (not r['plan'], bool(r['fingerprint'])))
