use super::*;
pub(super) fn checks(engine: &str) -> Vec<Check> {
    let (sessions, query) = if engine == "mysql" {
        ("Compare Threads_connected and Threads_running with max_connections. Group Performance Schema threads by account and check pool churn.",
         "Rank performance_schema.events_statements_summary_by_digest by SUM_TIMER_WAIT delta and rows examined per execution. Inspect the top digest with EXPLAIN FORMAT=JSON in isolation and check data_lock_waits.")
    } else {
        ("Group pg_stat_activity by state and wait_event_type. Check idle transactions, pg_blocking_pids and pool limits against max_connections.",
         "Rank pg_stat_statements by total_exec_time delta and shared_blks_read per call. Inspect the fingerprint using EXPLAIN (FORMAT JSON) in isolation. Check stale statistics and autovacuum progress.")
    };
    vec![
        check("Connection workload",sessions,vec![probe("DatabaseConnections","Maximum","connections",Above(200.))]),
        check("Deletion guard","Verify teardown permissions and recovery requirements before enabling deletion protection.",vec![flag("deletion_protection",true)]),
        check("Storage and memory headroom","Check growth, temporary spills, swap and storage autoscaling limits. Compare free memory with the engine cache before resizing.",vec![
            probe("FreeStorageSpace","Minimum","bytes",Below(5368709120.)),probe("FreeableMemory","Minimum","bytes",Below(268435456.))]),
        check("CPU and storage latency",query,vec![probe("CPUUtilization","Average","%",Above(80.)),
            probe("ReadLatency","Average","s",Above(0.02)), probe("WriteLatency","Average","s",Above(0.02))]),
        check("Low CPU demand","Check a full business cycle including batch peaks, credit usage and failover margin before pricing a smaller instance.",vec![probe("CPUUtilization","Average","%",Quiet(10.))]),
        check("Read and write intensity","Compare IOPS per transaction against normal traffic. Check scan volume, redundant writes and cache misses before tuning.",vec![probe("ReadIOPS","Average","ops/s",Above(3000.)),probe("WriteIOPS","Average","ops/s",Above(3000.))]),
    ]
}
