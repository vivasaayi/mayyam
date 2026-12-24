-- Mayyam | MySQL 8.0 | Run one named statement at a time.
-- MY01 Verify instrumentation first. Missing evidence is not zero activity.
SELECT @@performance_schema AS enabled,@@max_connections AS capacity,
 (SELECT enabled FROM performance_schema.setup_consumers WHERE name='statements_digest') AS digest_enabled;

-- MY02 Sample saturation and churn. Compare deltas for cumulative counters.
SELECT variable_name,variable_value FROM performance_schema.global_status
WHERE variable_name IN ('Uptime','Threads_connected','Threads_running','Connections',
 'Max_used_connections','Aborted_connects','Connection_errors_max_connections',
 'Created_tmp_tables','Created_tmp_disk_tables','Innodb_buffer_pool_reads',
 'Innodb_buffer_pool_read_requests','Innodb_log_waits','Innodb_deadlocks');

-- MY03 Blocker edges. No session text or bound values.
SELECT requesting_thread_id AS waiter,blocking_thread_id AS blocker,engine
FROM performance_schema.data_lock_waits LIMIT 25;

-- MY04 Metadata waits. Useful during DDL incidents.
SELECT object_type,object_schema,object_name,lock_type,owner_thread_id
FROM performance_schema.metadata_locks WHERE lock_status='PENDING' LIMIT 25;

-- MY05 High total database time. Timers are reported in picoseconds.
SELECT schema_name,digest,first_seen,last_seen,count_star,
 sum_timer_wait/1e12 AS total_s,avg_timer_wait/1e9 AS mean_ms,
 sum_errors,sum_rows_examined,sum_rows_sent,sum_rows_affected
FROM performance_schema.events_statements_summary_by_digest
WHERE digest IS NOT NULL ORDER BY sum_timer_wait DESC LIMIT 50;

-- MY06 Excessive reads. Evaluate the query shape before recommending an index.
SELECT schema_name,digest,first_seen,count_star,sum_rows_examined,sum_rows_sent,
 sum_no_index_used,sum_no_good_index_used,sum_select_full_join
FROM performance_schema.events_statements_summary_by_digest
WHERE digest IS NOT NULL AND sum_rows_examined>0 ORDER BY sum_rows_examined DESC LIMIT 25;

-- MY07 Temporary disk tables and sorts. Counts do not measure bytes.
SELECT schema_name,digest,first_seen,count_star,sum_created_tmp_tables,
 sum_created_tmp_disk_tables,sum_sort_merge_passes,sum_sort_rows
FROM performance_schema.events_statements_summary_by_digest
WHERE digest IS NOT NULL AND (sum_created_tmp_disk_tables>0 OR sum_sort_merge_passes>0)
ORDER BY sum_created_tmp_disk_tables DESC,sum_sort_merge_passes DESC LIMIT 25;

-- MY08 Table IO concentration.
SELECT object_schema,object_name,count_read,count_write,sum_timer_read/1e12 AS read_s,
 sum_timer_write/1e12 AS write_s
FROM performance_schema.table_io_waits_summary_by_table
WHERE object_schema NOT IN ('performance_schema','mysql','sys','information_schema')
ORDER BY sum_timer_wait DESC LIMIT 25;

-- MY09 Index reads. Reconcile with constraints and the full business cycle.
SELECT object_schema,object_name,index_name,count_fetch,sum_timer_fetch/1e12 AS fetch_s
FROM performance_schema.table_io_waits_summary_by_index_usage
WHERE index_name IS NOT NULL AND index_name<>'PRIMARY'
AND object_schema NOT IN ('performance_schema','mysql','sys','information_schema')
ORDER BY count_fetch LIMIT 25;

-- MY10 Storage footprint. Estimates for InnoDB.
SELECT table_schema,table_name,table_rows,data_length,index_length,data_free
FROM information_schema.tables WHERE table_type='BASE TABLE'
AND table_schema NOT IN ('performance_schema','mysql','sys','information_schema')
ORDER BY data_length+index_length DESC LIMIT 25;

-- MY11 Wait concentration by event type.
SELECT event_name,count_star,sum_timer_wait/1e12 AS total_s
FROM performance_schema.events_waits_summary_global_by_event_name
WHERE count_star>0 AND event_name<>'idle' ORDER BY sum_timer_wait DESC LIMIT 25;

-- MY12 Digest overflow. An overflow bucket means incomplete attribution.
SELECT count_star,first_seen,last_seen FROM performance_schema.events_statements_summary_by_digest
WHERE digest IS NULL;
