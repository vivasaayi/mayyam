-- PostgreSQL 18. Requires pg_stat_statements in public and permission to see IDs.
-- PG12 Heavy hitters. Observe two snapshots and rank by change, not lifetime total.
SELECT dbid,userid,toplevel,queryid::text AS fingerprint,stats_since,calls,
 total_exec_time AS exec_ms,mean_exec_time AS mean_ms,rows,
 shared_blks_read,shared_blks_hit,temp_blks_written,wal_bytes
FROM public.pg_stat_statements(false) WHERE queryid IS NOT NULL
ORDER BY total_exec_time DESC LIMIT 50;

-- PG13 Spill attribution. Exclude changes in stats_since across observations.
SELECT dbid,userid,toplevel,queryid::text AS fingerprint,stats_since,calls,
 temp_blks_read,temp_blks_written,
 temp_blks_written*current_setting('block_size')::bigint AS spill_bytes
FROM public.pg_stat_statements(false) WHERE temp_blks_written>0 AND queryid IS NOT NULL
ORDER BY temp_blks_written DESC LIMIT 25;
