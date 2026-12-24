-- Mayyam | PostgreSQL 18 | Run one named statement at a time.
-- PG01 Connection headroom. Count clients, not parallel workers.
SELECT current_setting('max_connections')::int AS capacity, count(*) AS clients,
 count(*) FILTER (WHERE state='active') AS active,
 count(*) FILTER (WHERE state LIKE 'idle in transaction%') AS idle_tx
FROM pg_stat_activity WHERE backend_type='client backend' AND pid<>pg_backend_pid();

-- PG02 Old transactions. Check age before attributing a vacuum delay.
SELECT pid, datname, query_id::text AS fingerprint, state, wait_event_type, wait_event,
 floor(extract(epoch FROM now()-xact_start)) AS age_s
FROM pg_stat_activity WHERE xact_start IS NOT NULL AND pid<>pg_backend_pid()
ORDER BY xact_start LIMIT 25;

-- PG03 Blocker edges. A PID identifies a point in time, not an action target.
SELECT pid AS waiter, unnest(pg_blocking_pids(pid)) AS blocker, wait_event,
 floor(extract(epoch FROM now()-query_start)) AS statement_age_s
FROM (SELECT pid,wait_event,query_start FROM pg_stat_activity WHERE wait_event_type='Lock' LIMIT 25) w LIMIT 50;

-- PG04 Latency context. Compare two snapshots for deltas. No statement text.
SELECT datname, stats_reset, xact_commit, xact_rollback, blks_read, blks_hit,
 temp_bytes, temp_files, deadlocks, blk_read_time, blk_write_time
FROM pg_stat_database WHERE datname IS NOT NULL ORDER BY temp_bytes DESC LIMIT 50;

-- PG05 IO pressure by backend. Timing requires track_io_timing.
SELECT backend_type, object, context, reads, read_bytes, writes, write_bytes,
 read_time, write_time, evictions, fsyncs, stats_reset
FROM pg_stat_io ORDER BY read_bytes DESC NULLS LAST LIMIT 50;

-- PG06 Vacuum candidates. Estimates are not proof of bloat.
SELECT schemaname,relname,n_live_tup,n_dead_tup,n_mod_since_analyze,
 last_autovacuum,last_autoanalyze
FROM pg_stat_user_tables ORDER BY n_dead_tup DESC LIMIT 25;

-- PG07 Storage by relation. Table bytes include TOAST. Index bytes are separate.
SELECT schemaname,relname,pg_table_size(relid) AS table_bytes,
 pg_indexes_size(relid) AS index_bytes,pg_total_relation_size(relid) AS total_bytes
FROM pg_stat_user_tables ORDER BY total_bytes DESC LIMIT 25;

-- PG08 Review low-use indexes. No automatic drops. Check full workload cycle.
SELECT s.schemaname,s.relname,s.indexrelname,s.idx_scan,s.last_idx_scan,
 pg_relation_size(s.indexrelid) AS bytes,i.indisvalid
FROM pg_stat_user_indexes s JOIN pg_index i USING(indexrelid)
WHERE NOT i.indisunique AND NOT i.indisprimary AND NOT i.indisexclusion
ORDER BY s.idx_scan,bytes DESC LIMIT 25;

-- PG09 WAL retention risk from slots. Check consumers before intervention.
SELECT slot_type,active,wal_status,safe_wal_size,
 CASE WHEN NOT pg_is_in_recovery() THEN pg_wal_lsn_diff(pg_current_wal_lsn(),restart_lsn) END AS retained_bytes
FROM pg_replication_slots ORDER BY retained_bytes DESC NULLS LAST LIMIT 25;

-- PG10 Backup continuity. Verify restore independently.
SELECT archived_count,failed_count,last_archived_time,last_failed_time,stats_reset
FROM pg_stat_archiver;

-- PG11 Query attribution capability. Check preload and installation per database.
SELECT current_setting('shared_preload_libraries') LIKE '%pg_stat_statements%' AS preload,
 current_setting('compute_query_id') AS query_ids,
 current_setting('pg_stat_statements.track',true) AS tracking,
 EXISTS(SELECT 1 FROM pg_extension e JOIN pg_namespace n ON n.oid=e.extnamespace
        WHERE e.extname='pg_stat_statements' AND n.nspname='public') AS installed;
