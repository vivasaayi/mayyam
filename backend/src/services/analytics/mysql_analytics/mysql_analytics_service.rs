// Copyright (c) 2025 Rajan Panneer Selvam
//
// Licensed under the Business Source License 1.1 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.mariadb.com/bsl11
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::config::Config;
use crate::errors::AppError;
use crate::models::database::{
    DatabaseAnalysis, DatabaseIssue, FrequentQuery, IndexStats, IssueCategory, IssueSeverity,
    PerformanceMetrics, QueryStatistics, SlowQuery, StorageMetrics, TableStats,
};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use std::collections::HashMap;

pub struct MySqlAnalyticsService;

impl MySqlAnalyticsService {
    pub fn new(_config: Config) -> Self {
        Self
    }

    pub async fn analyze_database(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<DatabaseAnalysis, AppError> {
        let query_stats = self.get_query_statistics(conn).await?;
        let performance_metrics = self.get_performance_metrics(conn).await?;
        let storage_metrics = self.get_storage_metrics(conn).await?;
        let mut issues = Vec::new();
        self.analyze_performance_issues(conn, &query_stats, &performance_metrics, &mut issues)
            .await?;
        self.analyze_storage_issues(&performance_metrics, &storage_metrics, &mut issues)
            .await?;
        self.analyze_security_issues(conn, &mut issues).await?;
        self.analyze_configuration_issues(conn, &mut issues).await?;

        Ok(DatabaseAnalysis {
            issues,
            query_stats: Some(query_stats),
            performance_metrics,
            cost_analysis: None, // Server statistics do not establish billing rates.
        })
    }

    async fn get_query_statistics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<QueryStatistics, AppError> {
        const SUMMARY_SQL: &str = r#"
            SELECT
                CAST(IFNULL(SUM(COUNT_STAR), 0) AS SIGNED) AS total_queries,
                CAST(IFNULL(
                    SUM(
                        CASE
                            WHEN AVG_TIMER_WAIT >= 1000000000000 THEN COUNT_STAR
                            ELSE 0
                        END
                    ),
                    0
                ) AS SIGNED) AS slow_queries,
                (IFNULL(SUM(SUM_TIMER_WAIT) / NULLIF(SUM(COUNT_STAR), 0) / 1000000000, 0) + 0e0) AS avg_query_time_ms
            FROM performance_schema.events_statements_summary_by_digest
            WHERE DIGEST_TEXT IS NOT NULL AND SCHEMA_NAME = DATABASE()
        "#;

        let summary_row = conn
            .query_one_raw(Statement::from_string(
                DbBackend::MySql,
                SUMMARY_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let (total_queries, slow_queries, avg_query_time_ms) = if let Some(row) = summary_row {
            let total_queries = row
                .try_get::<i64>("", "total_queries")
                .map_err(AppError::Database)?;
            let slow_queries = row
                .try_get::<i64>("", "slow_queries")
                .map_err(AppError::Database)?;
            let avg_query_time_ms = row
                .try_get::<f64>("", "avg_query_time_ms")
                .map_err(AppError::Database)?;

            (total_queries, slow_queries, avg_query_time_ms)
        } else {
            (0, 0, 0.0)
        };

        let top_slow_queries = self.get_top_slow_queries(conn).await?;
        let frequent_queries = self.get_frequent_queries(conn).await?;

        Ok(QueryStatistics {
            total_queries,
            slow_queries,
            avg_query_time_ms,
            top_slow_queries,
            frequent_queries,
        })
    }

    async fn get_top_slow_queries(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<SlowQuery>, AppError> {
        const SLOW_QUERIES_SQL: &str = r#"
            SELECT
                DIGEST_TEXT AS query_text,
                (IFNULL(AVG_TIMER_WAIT / 1000000000, 0) + 0e0) AS avg_time_ms,
                CAST(COUNT_STAR AS SIGNED) AS exec_count,
                LAST_SEEN AS last_seen
            FROM performance_schema.events_statements_summary_by_digest
            WHERE DIGEST_TEXT IS NOT NULL AND SCHEMA_NAME = DATABASE()
            ORDER BY AVG_TIMER_WAIT DESC
            LIMIT 5
        "#;

        let rows = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                SLOW_QUERIES_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let mut results = Vec::new();
        for row in rows {
            let query_text = row
                .try_get::<String>("", "query_text")
                .map_err(AppError::Database)?;
            let avg_time_ms = row
                .try_get::<f64>("", "avg_time_ms")
                .map_err(AppError::Database)?;
            let exec_count = row
                .try_get::<i64>("", "exec_count")
                .map_err(AppError::Database)?;
            let last_seen = row
                .try_get::<Option<DateTime<Utc>>>("", "last_seen")
                .map_err(AppError::Database)?;

            results.push(SlowQuery {
                query: truncate_query(query_text),
                avg_execution_time_ms: avg_time_ms,
                execution_count: exec_count,
                last_execution: last_seen,
                query_plan: None,
            });
        }

        Ok(results)
    }

    async fn get_frequent_queries(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<FrequentQuery>, AppError> {
        const FREQUENT_QUERIES_SQL: &str = r#"
            SELECT
                DIGEST_TEXT AS query_text,
                CAST(COUNT_STAR AS SIGNED) AS exec_count,
                (IFNULL((SUM_TIMER_WAIT / NULLIF(COUNT_STAR, 0)) / 1000000000, 0) + 0e0) AS avg_time_ms,
                (IFNULL(SUM_TIMER_WAIT / 1000000000, 0) + 0e0) AS total_time_ms
            FROM performance_schema.events_statements_summary_by_digest
            WHERE DIGEST_TEXT IS NOT NULL AND SCHEMA_NAME = DATABASE()
            ORDER BY COUNT_STAR DESC
            LIMIT 5
        "#;

        let rows = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                FREQUENT_QUERIES_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let mut results = Vec::new();
        for row in rows {
            let query_text = row
                .try_get::<String>("", "query_text")
                .map_err(AppError::Database)?;
            let exec_count = row
                .try_get::<i64>("", "exec_count")
                .map_err(AppError::Database)?;
            let avg_time_ms = row
                .try_get::<f64>("", "avg_time_ms")
                .map_err(AppError::Database)?;
            let total_time_ms = row
                .try_get::<f64>("", "total_time_ms")
                .map_err(AppError::Database)?;

            results.push(FrequentQuery {
                query: truncate_query(query_text),
                execution_count: exec_count,
                avg_execution_time_ms: avg_time_ms,
                total_time_ms,
            });
        }

        Ok(results)
    }

    async fn get_performance_metrics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<PerformanceMetrics, AppError> {
        const STATUS_SQL: &str = r#"
            SELECT
                CAST(SUM(CASE WHEN VARIABLE_NAME = 'Threads_connected' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END) AS SIGNED) AS threads_connected,
                CAST(SUM(CASE WHEN VARIABLE_NAME = 'Threads_running' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END) AS SIGNED) AS threads_running,
                CAST(SUM(CASE WHEN VARIABLE_NAME = 'Innodb_buffer_pool_read_requests' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END) AS SIGNED) AS buffer_read_requests,
                CAST(SUM(CASE WHEN VARIABLE_NAME = 'Innodb_buffer_pool_reads' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END) AS SIGNED) AS buffer_reads,
                CAST(SUM(CASE WHEN VARIABLE_NAME = 'Innodb_deadlocks' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END) AS SIGNED) AS deadlocks
            FROM performance_schema.global_status
            WHERE VARIABLE_NAME IN (
                'Threads_connected',
                'Threads_running',
                'Innodb_buffer_pool_read_requests',
                'Innodb_buffer_pool_reads',
                'Innodb_deadlocks'
            )
        "#;

        let status_row = conn
            .query_one_raw(Statement::from_string(
                DbBackend::MySql,
                STATUS_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?
            .ok_or_else(|| {
                AppError::Internal(
                    "Unable to collect performance schema status data for MySQL".to_string(),
                )
            })?;

        let threads_connected = status_row
            .try_get::<i64>("", "threads_connected")
            .map_err(AppError::Database)?;
        let threads_running = status_row
            .try_get::<i64>("", "threads_running")
            .map_err(AppError::Database)?;
        let buffer_read_requests = status_row
            .try_get::<i64>("", "buffer_read_requests")
            .map_err(AppError::Database)?;
        let buffer_reads = status_row
            .try_get::<i64>("", "buffer_reads")
            .map_err(AppError::Database)?;
        let deadlocks = status_row
            .try_get::<i64>("", "deadlocks")
            .map_err(AppError::Database)?;
        let buffer_hit_ratio = if buffer_read_requests > 0 {
            1.0 - (buffer_reads as f64 / buffer_read_requests as f64)
        } else {
            1.0
        };

        let blocked_queries = self.count_blocked_queries(conn).await?;
        let table_stats = self.collect_table_stats(conn).await?;
        let index_stats = self.collect_index_stats(conn).await?;

        Ok(PerformanceMetrics {
            connection_count: threads_connected as i32,
            active_sessions: threads_running as i32,
            idle_sessions: (threads_connected - threads_running).max(0) as i32,
            buffer_hit_ratio,
            cache_hit_ratio: buffer_hit_ratio,
            deadlocks,
            blocked_queries,
            table_stats,
            index_stats,
        })
    }

    async fn count_blocked_queries(&self, conn: &DatabaseConnection) -> Result<i64, AppError> {
        const BLOCKED_SQL: &str = r#"
            SELECT COUNT(*) AS blocked
            FROM information_schema.processlist
            WHERE (STATE LIKE 'Waiting%' OR STATE LIKE 'Locked%')
              AND COMMAND NOT IN ('Sleep', 'Daemon')
        "#;

        match conn
            .query_one_raw(Statement::from_string(
                DbBackend::MySql,
                BLOCKED_SQL.to_string(),
            ))
            .await
        {
            Ok(Some(row)) => row
                .try_get::<i64>("", "blocked")
                .map_err(AppError::Database),
            Ok(None) => Ok(0),
            Err(err) => {
                tracing::warn!("Unable to query blocked sessions: {}", err);
                Ok(0)
            }
        }
    }

    async fn collect_table_stats(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<TableStats>, AppError> {
        const TABLE_STATS_SQL: &str = r#"
            SELECT
                t.TABLE_NAME,
                CAST(t.TABLE_ROWS AS SIGNED) AS TABLE_ROWS,
                CAST(t.DATA_LENGTH AS SIGNED) AS DATA_LENGTH,
                CAST(t.INDEX_LENGTH AS SIGNED) AS INDEX_LENGTH,
                io.unindexed_fetches,
                io.indexed_fetches
            FROM information_schema.tables t
            LEFT JOIN (
                SELECT OBJECT_SCHEMA, OBJECT_NAME,
                    CAST(SUM(CASE WHEN INDEX_NAME IS NULL THEN COUNT_FETCH ELSE 0 END) AS SIGNED) AS unindexed_fetches,
                    CAST(SUM(CASE WHEN INDEX_NAME IS NOT NULL THEN COUNT_FETCH ELSE 0 END) AS SIGNED) AS indexed_fetches
                FROM performance_schema.table_io_waits_summary_by_index_usage
                WHERE OBJECT_SCHEMA = DATABASE()
                GROUP BY OBJECT_SCHEMA, OBJECT_NAME
            ) io ON io.OBJECT_SCHEMA = t.TABLE_SCHEMA AND io.OBJECT_NAME = t.TABLE_NAME
            WHERE t.TABLE_SCHEMA = DATABASE() AND t.TABLE_TYPE = 'BASE TABLE'
            ORDER BY (t.DATA_LENGTH + t.INDEX_LENGTH) DESC
            LIMIT 50
        "#;

        let rows = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                TABLE_STATS_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let mut stats = Vec::new();
        for row in rows {
            let table_name = row
                .try_get::<String>("", "TABLE_NAME")
                .map_err(AppError::Database)?;
            let table_rows = row.try_get::<i64>("", "TABLE_ROWS").unwrap_or(0);
            let data_length = row.try_get::<i64>("", "DATA_LENGTH").unwrap_or(0);
            let index_length = row.try_get::<i64>("", "INDEX_LENGTH").unwrap_or(0);
            stats.push(TableStats {
                name: table_name,
                size_bytes: data_length + index_length,
                total_rows: table_rows,
                sequential_scans: row
                    .try_get::<Option<i64>>("", "unindexed_fetches")?
                    .unwrap_or(0),
                index_scans: row
                    .try_get::<Option<i64>>("", "indexed_fetches")?
                    .unwrap_or(0),
                live_row_count: table_rows,
                dead_row_count: 0,
                last_vacuum: None,
                last_analyze: None,
            });
        }

        Ok(stats)
    }

    async fn collect_index_stats(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<IndexStats>, AppError> {
        const INDEX_STATS_SQL: &str = r#"
            SELECT
                s.TABLE_NAME,
                s.INDEX_NAME,
                MAX(CASE WHEN s.NON_UNIQUE = 0 THEN 1 ELSE 0 END) AS is_unique,
                MAX(CASE WHEN s.INDEX_NAME = 'PRIMARY' THEN 1 ELSE 0 END) AS is_primary,
                CAST(IFNULL(MAX(u.COUNT_READ), 0) AS SIGNED) AS idx_reads,
                CAST(IFNULL(MAX(u.COUNT_STAR), 0) AS SIGNED) AS idx_access
            FROM information_schema.statistics s
            LEFT JOIN performance_schema.table_io_waits_summary_by_index_usage u
                ON u.OBJECT_SCHEMA = s.TABLE_SCHEMA
               AND u.OBJECT_NAME = s.TABLE_NAME
               AND u.INDEX_NAME = s.INDEX_NAME
            WHERE s.TABLE_SCHEMA = DATABASE()
            GROUP BY s.TABLE_NAME, s.INDEX_NAME
            ORDER BY idx_reads DESC
            LIMIT 50
        "#;

        let rows = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                INDEX_STATS_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let mut stats = Vec::new();
        for row in rows {
            let table_name = row
                .try_get::<String>("", "TABLE_NAME")
                .map_err(AppError::Database)?;
            let index_name = row
                .try_get::<String>("", "INDEX_NAME")
                .map_err(AppError::Database)?;
            let is_unique = row.try_get::<i64>("", "is_unique").unwrap_or(0) == 1;
            let is_primary = row.try_get::<i64>("", "is_primary").unwrap_or(0) == 1;
            let idx_reads = row.try_get::<i64>("", "idx_reads").unwrap_or(0);
            let idx_access = row.try_get::<i64>("", "idx_access").unwrap_or(0);

            stats.push(IndexStats {
                name: index_name,
                table_name,
                size_bytes: 0,
                is_unique,
                is_primary,
                index_scans: idx_reads,
                rows_fetched: idx_access,
                unused_since: None,
            });
        }

        Ok(stats)
    }

    async fn analyze_performance_issues(
        &self,
        conn: &DatabaseConnection,
        query_stats: &QueryStatistics,
        metrics: &PerformanceMetrics,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        if query_stats.avg_query_time_ms > 500.0 {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Performance,
                title: "High average query latency".to_string(),
                description: format!(
                    "Average query execution time is {:.2} ms which exceeds the recommended threshold",
                    query_stats.avg_query_time_ms
                ),
                recommendation:
                    "Investigate slow queries using performance_schema and add indexes or rewrite queries where necessary.".to_string(),
                affected_objects: query_stats
                    .top_slow_queries
                    .iter()
                    .map(|slow| truncate_query(slow.query.clone()))
                    .collect(),
            });
        }

        if query_stats.slow_queries > (query_stats.total_queries / 10) {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Performance,
                title: "Elevated number of slow queries".to_string(),
                description: format!(
                    "{} out of {} queries exceed the slow threshold",
                    query_stats.slow_queries, query_stats.total_queries
                ),
                recommendation:
                    "Enable the slow query log and review the top slow statements to optimise execution plans.".to_string(),
                affected_objects: query_stats
                    .top_slow_queries
                    .iter()
                    .map(|slow| truncate_query(slow.query.clone()))
                    .collect(),
            });
        }

        if metrics.buffer_hit_ratio < 0.90 {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Performance,
                title: "Low InnoDB buffer pool hit ratio".to_string(),
                description: format!(
                    "Buffer pool hit ratio is {:.2}%. Consider increasing the buffer pool size or reviewing workload patterns.",
                    metrics.buffer_hit_ratio * 100.0
                ),
                recommendation:
                    "Review innodb_buffer_pool_size configuration and monitor working set size.".to_string(),
                affected_objects: vec![],
            });
        }

        if metrics.blocked_queries > 0 {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Performance,
                title: "Detected blocked queries".to_string(),
                description: format!(
                    "{} sessions are currently waiting on locks or resources.",
                    metrics.blocked_queries
                ),
                recommendation:
                    "Inspect INFORMATION_SCHEMA.PROCESSLIST for blocking transactions and optimise concurrency.".to_string(),
                affected_objects: vec![],
            });
        }

        const LONG_RUNNING_SQL: &str = r#"
            SELECT ID, USER, HOST, DB, COMMAND, TIME, STATE, INFO
            FROM information_schema.processlist
            WHERE COMMAND NOT IN ('Sleep', 'Daemon')
              AND TIME > 30
            ORDER BY TIME DESC
            LIMIT 5
        "#;

        if let Ok(rows) = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                LONG_RUNNING_SQL.to_string(),
            ))
            .await
        {
            if !rows.is_empty() {
                let affected: Vec<String> = rows
                    .into_iter()
                    .filter_map(|row| {
                        let id = row.try_get::<i64>("", "ID").ok();
                        let user = row.try_get::<String>("", "USER").ok();
                        let time = row.try_get::<i64>("", "TIME").ok();
                        id.and_then(|id| {
                            user.map(|user| {
                                format!("{} ({}s) [session {}]", user, time.unwrap_or(0), id)
                            })
                        })
                    })
                    .collect();

                if !affected.is_empty() {
                    issues.push(DatabaseIssue {
                        severity: IssueSeverity::High,
                        category: IssueCategory::Performance,
                        title: "Long running sessions detected".to_string(),
                        description:
                            "Several sessions have been executing for more than 30 seconds.".to_string(),
                        recommendation:
                            "Review the identified sessions and consider terminating or optimising the underlying queries.".to_string(),
                        affected_objects: affected,
                    });
                }
            }
        }

        Ok(())
    }

    async fn analyze_storage_issues(
        &self,
        metrics: &PerformanceMetrics,
        storage_metrics: &StorageMetrics,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        if let Some((table, size)) = storage_metrics
            .top_tables_by_size
            .iter()
            .max_by_key(|entry| entry.1)
        {
            if storage_metrics.total_bytes > 0
                && (*size as f64 / storage_metrics.total_bytes as f64) > 0.5
            {
                issues.push(DatabaseIssue {
                    severity: IssueSeverity::Medium,
                    category: IssueCategory::Storage,
                    title: "Single table dominates storage".to_string(),
                    description: format!(
                        "Table {} accounts for {:.2}% of total storage.",
                        table,
                        (*size as f64 / storage_metrics.total_bytes as f64) * 100.0
                    ),
                    recommendation:
                        "Consider partitioning or archiving data from the oversized table."
                            .to_string(),
                    affected_objects: vec![table.clone()],
                });
            }
        }

        let unindexed_reads: Vec<String> = metrics
            .table_stats
            .iter()
            .filter(|table| {
                table.sequential_scans > 1000
                    && table.sequential_scans > table.index_scans.saturating_mul(10)
            })
            .map(|table| table.name.clone())
            .collect();

        if !unindexed_reads.is_empty() {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Storage,
                title: "Review unindexed table reads".to_string(),
                description:
                    "Unindexed row fetches exceed indexed fetches by more than ten to one."
                        .to_string(),
                recommendation:
                    "Review query access patterns on the listed tables and add appropriate indexes."
                        .to_string(),
                affected_objects: unindexed_reads,
            });
        }

        Ok(())
    }

    async fn analyze_security_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        const WEAK_USERS_SQL: &str = r#"
            SELECT USER, HOST
            FROM mysql.user
            WHERE (authentication_string IS NULL OR authentication_string = '')
              AND (plugin IS NULL OR plugin NOT IN ('unix_socket', 'auth_socket'))
        "#;

        if let Ok(rows) = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                WEAK_USERS_SQL.to_string(),
            ))
            .await
        {
            if !rows.is_empty() {
                let users: Vec<String> = rows
                    .into_iter()
                    .filter_map(|row| {
                        let user = row.try_get::<String>("", "USER").ok();
                        let host = row.try_get::<String>("", "HOST").ok();
                        user.zip(host)
                            .map(|(user, host)| format!("{}@{}", user, host))
                    })
                    .collect();

                if !users.is_empty() {
                    issues.push(DatabaseIssue {
                        severity: IssueSeverity::High,
                        category: IssueCategory::Security,
                        title: "Accounts without passwords".to_string(),
                        description: "The following accounts have empty passwords or rely on insecure authentication plugins.".to_string(),
                        recommendation:
                            "Set strong passwords for the listed accounts or remove them if they are unused.".to_string(),
                        affected_objects: users,
                    });
                }
            }
        }

        const LOCAL_INFILE_SQL: &str = r#"
            SELECT VARIABLE_VALUE
            FROM performance_schema.global_variables
            WHERE VARIABLE_NAME = 'local_infile'
        "#;

        if let Ok(Some(row)) = conn
            .query_one_raw(Statement::from_string(
                DbBackend::MySql,
                LOCAL_INFILE_SQL.to_string(),
            ))
            .await
        {
            if row
                .try_get::<String>("", "VARIABLE_VALUE")
                .unwrap_or_else(|_| "OFF".to_string())
                .eq_ignore_ascii_case("ON")
            {
                issues.push(DatabaseIssue {
                    severity: IssueSeverity::Medium,
                    category: IssueCategory::Security,
                    title: "local_infile enabled".to_string(),
                    description:
                        "LOCAL INFILE is enabled, which can be abused to read arbitrary files if SQL injection occurs.".to_string(),
                    recommendation:
                        "Disable LOCAL INFILE unless specifically required, or restrict to trusted users.".to_string(),
                    affected_objects: vec!["global variable local_infile".to_string()],
                });
            }
        }

        Ok(())
    }

    async fn analyze_configuration_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        const VARIABLES_SQL: &str = r#"
            SELECT VARIABLE_NAME, VARIABLE_VALUE
            FROM performance_schema.global_variables
            WHERE VARIABLE_NAME IN (
                'slow_query_log',
                'long_query_time',
                'innodb_log_file_size',
                'innodb_buffer_pool_size',
                'max_connections'
            )
        "#;

        let rows = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                VARIABLES_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?;

        let mut vars = HashMap::new();
        for row in rows {
            if let (Ok(name), Ok(value)) = (
                row.try_get::<String>("", "VARIABLE_NAME"),
                row.try_get::<String>("", "VARIABLE_VALUE"),
            ) {
                vars.insert(name.to_lowercase(), value);
            }
        }

        if vars
            .get("slow_query_log")
            .map(|value| value.eq_ignore_ascii_case("OFF"))
            .unwrap_or(true)
        {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Configuration,
                title: "Slow query log disabled".to_string(),
                description:
                    "The slow query log is disabled which hinders performance troubleshooting."
                        .to_string(),
                recommendation:
                    "Enable slow_query_log and set a long_query_time appropriate for your workload."
                        .to_string(),
                affected_objects: vec![],
            });
        }

        if let Some(long_query_time) = vars.get("long_query_time") {
            if long_query_time.parse::<f64>().unwrap_or(10.0) > 5.0 {
                issues.push(DatabaseIssue {
                    severity: IssueSeverity::Low,
                    category: IssueCategory::Configuration,
                    title: "long_query_time is high".to_string(),
                    description: format!(
                        "long_query_time is set to {} seconds, reducing slow query visibility.",
                        long_query_time
                    ),
                    recommendation:
                        "Lower long_query_time to capture more actionable slow queries (e.g. 2 seconds).".to_string(),
                    affected_objects: vec![],
                });
            }
        }

        if let (Some(buffer_pool), Some(log_file)) = (
            vars.get("innodb_buffer_pool_size"),
            vars.get("innodb_log_file_size"),
        ) {
            let buffer_pool_bytes = buffer_pool.parse::<f64>().unwrap_or(0.0);
            let log_file_bytes = log_file.parse::<f64>().unwrap_or(0.0);
            if buffer_pool_bytes > 0.0 && log_file_bytes < buffer_pool_bytes * 0.05 {
                issues.push(DatabaseIssue {
                    severity: IssueSeverity::Low,
                    category: IssueCategory::Configuration,
                    title: "InnoDB log file size small relative to buffer pool".to_string(),
                    description:
                        "innodb_log_file_size is small compared to the buffer pool, which can increase checkpoint activity.".to_string(),
                    recommendation:
                        "Increase innodb_log_file_size to around 10% of the buffer pool to improve write throughput.".to_string(),
                    affected_objects: vec![
                        format!("innodb_log_file_size={} bytes", log_file_bytes as i64),
                    ],
                });
            }
        }

        if let Some(max_connections) = vars
            .get("max_connections")
            .and_then(|value| value.parse::<i64>().ok())
        {
            if max_connections > 0 {
                if let Ok(Some(status_row)) = conn
                    .query_one_raw(Statement::from_string(
                        DbBackend::MySql,
                        "SELECT (
                            SUM(CASE WHEN VARIABLE_NAME = 'Threads_connected' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 0 END)
                           / CAST(SUM(CASE WHEN VARIABLE_NAME = 'max_used_connections' THEN CAST(VARIABLE_VALUE AS UNSIGNED) ELSE 1 END) AS DECIMAL(18,2))
                        ) AS connection_ratio
                        FROM performance_schema.global_status
                        WHERE VARIABLE_NAME IN ('Threads_connected', 'max_used_connections')"
                            .to_string(),
                    ))
                    .await
                {
                    if let Ok(ratio) = status_row
                        .try_get::<Option<f64>>("", "connection_ratio")
                        .map_err(AppError::Database)
                    {
                        if ratio.unwrap_or(0.0) > 0.8 {
                            issues.push(DatabaseIssue {
                                severity: IssueSeverity::Medium,
                                category: IssueCategory::Configuration,
                                title: "Connections approaching max_connections".to_string(),
                                description:
                                    "Threads_connected is approaching the configured max_connections.".to_string(),
                                recommendation:
                                    "Increase max_connections or tune connection pooling to avoid saturation.".to_string(),
                                affected_objects: vec![format!("max_connections={}", max_connections)],
                            });
                        }
                    }
                }
            }
        }

        Ok(())
    }

    async fn get_storage_metrics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<StorageMetrics, AppError> {
        const STORAGE_SQL: &str = r#"
            SELECT
                CAST(IFNULL(SUM(DATA_LENGTH + INDEX_LENGTH), 0) AS SIGNED) AS total_bytes,
                CAST(IFNULL(SUM(DATA_LENGTH), 0) AS SIGNED) AS data_bytes,
                CAST(IFNULL(SUM(INDEX_LENGTH), 0) AS SIGNED) AS index_bytes,
                CAST(IFNULL(SUM(DATA_FREE), 0) AS SIGNED) AS free_bytes
            FROM information_schema.tables
            WHERE TABLE_SCHEMA = DATABASE()
        "#;

        let storage_row = conn
            .query_one_raw(Statement::from_string(
                DbBackend::MySql,
                STORAGE_SQL.to_string(),
            ))
            .await
            .map_err(AppError::Database)?
            .ok_or_else(|| {
                AppError::Internal("Unable to compute storage metrics for MySQL schema".to_string())
            })?;

        let total_bytes = storage_row
            .try_get::<i64>("", "total_bytes")
            .map_err(AppError::Database)?;
        let data_bytes = storage_row
            .try_get::<i64>("", "data_bytes")
            .map_err(AppError::Database)?;
        let index_bytes = storage_row
            .try_get::<i64>("", "index_bytes")
            .map_err(AppError::Database)?;
        let free_bytes = storage_row
            .try_get::<i64>("", "free_bytes")
            .map_err(AppError::Database)?;

        const TOP_TABLES_SQL: &str = r#"
            SELECT
                TABLE_NAME,
                CAST(DATA_LENGTH + INDEX_LENGTH AS SIGNED) AS total_size
            FROM information_schema.tables
            WHERE TABLE_SCHEMA = DATABASE()
            ORDER BY total_size DESC
            LIMIT 10
        "#;

        let mut top_tables = HashMap::new();
        if let Ok(rows) = conn
            .query_all_raw(Statement::from_string(
                DbBackend::MySql,
                TOP_TABLES_SQL.to_string(),
            ))
            .await
        {
            for row in rows {
                let table_name = row
                    .try_get::<String>("", "TABLE_NAME")
                    .map_err(AppError::Database)?;
                let total_size = row
                    .try_get::<i64>("", "total_size")
                    .map_err(AppError::Database)?;
                top_tables.insert(table_name, total_size);
            }
        }

        Ok(StorageMetrics {
            total_bytes,
            user_data_bytes: data_bytes,
            index_bytes,
            free_space_bytes: free_bytes,
            growth_rate: 0.0,
            estimate_days_until_full: None,
            top_tables_by_size: top_tables,
        })
    }
}

fn truncate_query(query: String) -> String {
    const MAX_LEN: usize = 512;
    if query.len() > MAX_LEN {
        let mut truncated = query.chars().take(MAX_LEN).collect::<String>();
        truncated.push('…');
        truncated
    } else {
        query
    }
}
