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
    PerformanceMetrics, QueryStatistics, SlowQuery, TableStats,
};
use crate::utils::database_ext::DatabaseConnectionExt;
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseConnection, DbBackend, Statement};

pub struct PostgresAnalyticsService;

impl PostgresAnalyticsService {
    pub fn new(_config: Config) -> Self {
        Self
    }

    pub async fn analyze_database(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<DatabaseAnalysis, AppError> {
        let mut analysis = DatabaseAnalysis {
            issues: Vec::new(),
            query_stats: self.get_query_statistics(conn).await?,
            performance_metrics: self.get_performance_metrics(conn).await?,
            cost_analysis: None, // No billing or price data in PostgreSQL catalogs.
        };

        if analysis.query_stats.is_none() {
            analysis.issues.push(DatabaseIssue {
                severity: IssueSeverity::Info,
                category: IssueCategory::Configuration,
                title: "Statement statistics unavailable".into(),
                description: "No readable pg_stat_statements sample for this database.".into(),
                recommendation: "Check extension availability and monitoring permissions.".into(),
                affected_objects: vec![],
            });
        }
        // Analyze and collect issues
        self.analyze_performance_issues(conn, &mut analysis.issues)
            .await?;
        self.analyze_storage_issues(conn, &mut analysis.issues)
            .await?;
        self.analyze_security_issues(conn, &mut analysis.issues)
            .await?;
        self.analyze_configuration_issues(conn, &mut analysis.issues)
            .await?;

        Ok(analysis)
    }

    async fn get_query_statistics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Option<QueryStatistics>, AppError> {
        let available = conn.query_one(Statement::from_string(DbBackend::Postgres,
            "SELECT to_regclass('pg_stat_statements') IS NOT NULL AND
             'pg_stat_statements' = ANY(regexp_split_to_array(current_setting('shared_preload_libraries', true), ', *')) AS ready"
        )).await?;
        if !available
            .try_get::<Option<bool>, _>("ready")?
            .unwrap_or(false)
        {
            return Ok(None);
        }
        let stats = conn
            .query_one(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT SUM(calls)::bigint AS total_queries,
                COALESCE(SUM(calls) FILTER (WHERE mean_exec_time > 1000),0)::bigint AS slow_queries,
                SUM(total_exec_time) / NULLIF(SUM(calls)::float,0) AS avg_query_time
            FROM pg_stat_statements
            WHERE dbid = (SELECT oid FROM pg_database WHERE datname = current_database())
              AND userid = (SELECT oid FROM pg_roles WHERE rolname = current_user)
        "#,
            ))
            .await?;
        let Some(total_queries) = stats.try_get::<Option<i64>, _>("total_queries")? else {
            return Ok(None);
        };
        if total_queries == 0 {
            return Ok(None);
        }
        let slow_queries = self.get_slow_queries(conn).await?;
        let frequent_queries = self.get_frequent_queries(conn).await?;

        Ok(Some(QueryStatistics {
            total_queries,
            slow_queries: stats.try_get::<i64, _>("slow_queries")?,
            avg_query_time_ms: stats.try_get::<f64, _>("avg_query_time")?,
            top_slow_queries: slow_queries,
            frequent_queries,
        }))
    }

    async fn get_performance_metrics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<PerformanceMetrics, AppError> {
        let stats = conn.query_one(Statement::from_string(
            DbBackend::Postgres,
            r#"
            SELECT
                (SELECT setting::int FROM pg_settings WHERE name = 'max_connections') as max_conn,
                (SELECT count(*)::int FROM pg_stat_activity WHERE backend_type = 'client backend') as current_conn,
                (SELECT count(*)::int FROM pg_stat_activity WHERE backend_type = 'client backend' AND state = 'idle') as idle_conn,
                (SELECT COALESCE(sum(blks_hit)::float / NULLIF(sum(blks_hit) + sum(blks_read),0),0) FROM pg_stat_database WHERE datname = current_database()) as buffer_ratio,
                (SELECT deadlocks FROM pg_stat_database WHERE datname = current_database()) AS deadlocks,
                (SELECT count(*) FROM pg_locks WHERE granted = false) as blocked_queries
            "#,
        ))
            .await
            .map_err(AppError::Database)?;

        let table_stats = self.get_table_statistics(conn).await?;
        let index_stats = self.get_index_statistics(conn).await?;

        Ok(PerformanceMetrics {
            connection_count: stats.try_get::<i32, _>("current_conn")?,
            active_sessions: stats.try_get::<i32, _>("current_conn")?
                - stats.try_get::<i32, _>("idle_conn")?,
            idle_sessions: stats.try_get::<i32, _>("idle_conn")?,
            buffer_hit_ratio: stats.try_get::<f64, _>("buffer_ratio")?,
            cache_hit_ratio: stats.try_get::<f64, _>("buffer_ratio")?,
            deadlocks: stats.try_get::<i64, _>("deadlocks")?,
            blocked_queries: stats.try_get::<i64, _>("blocked_queries")?,
            table_stats,
            index_stats,
        })
    }

    async fn analyze_performance_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        // Check for missing indexes on frequently queried columns
        let missing_indexes = conn.query_all(Statement::from_string(
            DbBackend::Postgres,
            r#"
            SELECT schemaname, tablename, rows_per_scan
            FROM (
                SELECT schemaname, relname AS tablename,
                    CASE WHEN seq_scan > 0 THEN (seq_tup_read::float / seq_scan) ELSE 0 END as rows_per_scan
                FROM pg_stat_user_tables
                WHERE seq_scan > 0
            ) t
            WHERE rows_per_scan > 1000
            ORDER BY rows_per_scan DESC
            LIMIT 10
            "#,
        ))
            .await
            .map_err(AppError::Database)?;

        for row in missing_indexes {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Performance,
                title: format!(
                    "Review sequential scans on table {}",
                    row.try_get::<String, _>("tablename")?
                ),
                description: format!(
                    "Table {} is frequently scanned with {} rows per scan on average",
                    row.try_get::<String, _>("tablename")?,
                    row.try_get::<f64, _>("rows_per_scan")?
                ),
                recommendation: "Consider adding an index on the commonly queried columns"
                    .to_string(),
                affected_objects: vec![format!(
                    "{}.{}",
                    row.try_get::<String, _>("schemaname")?,
                    row.try_get::<String, _>("tablename")?
                )],
            });
        }

        // Add more performance issue checks...
        Ok(())
    }
    async fn get_table_statistics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<TableStats>, AppError> {
        let stats = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                s.relname as table_name,
                pg_table_size(c.oid) as table_size,
                n_live_tup as row_count,
                n_dead_tup as dead_rows,
                seq_scan,
                COALESCE(idx_scan,0) AS idx_scan,
                last_vacuum,
                last_analyze
            FROM pg_stat_user_tables s
            JOIN pg_class c ON s.relid = c.oid
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        let mut table_stats = Vec::new();
        for row in stats {
            table_stats.push(TableStats {
                name: row.try_get::<String, _>("table_name")?,
                size_bytes: row.try_get::<i64, _>("table_size")?,
                total_rows: row.try_get::<i64, _>("row_count")?,
                sequential_scans: row.try_get::<i64, _>("seq_scan")?,
                index_scans: row.try_get::<i64, _>("idx_scan")?,
                live_row_count: row.try_get::<i64, _>("row_count")?,
                dead_row_count: row.try_get::<i64, _>("dead_rows")?,
                last_vacuum: row.try_get::<Option<DateTime<Utc>>, _>("last_vacuum")?,
                last_analyze: row.try_get::<Option<DateTime<Utc>>, _>("last_analyze")?,
            });
        }

        Ok(table_stats)
    }

    async fn get_index_statistics(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<IndexStats>, AppError> {
        let stats = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                i.relname as index_name,
                t.relname as table_name,
                pg_relation_size(i.oid) as index_size,
                idx_scan,
                idx_tup_read,
                indisunique,
                indisprimary
            FROM pg_stat_user_indexes s
            JOIN pg_class i ON s.indexrelid = i.oid
            JOIN pg_class t ON s.relid = t.oid
            JOIN pg_index idx ON s.indexrelid = idx.indexrelid
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        let mut index_stats = Vec::new();
        for row in stats {
            index_stats.push(IndexStats {
                name: row.try_get::<String, _>("index_name")?,
                table_name: row.try_get::<String, _>("table_name")?,
                size_bytes: row.try_get::<i64, _>("index_size")?,
                is_unique: row.try_get::<bool, _>("indisunique")?,
                is_primary: row.try_get::<bool, _>("indisprimary")?,
                index_scans: row.try_get::<i64, _>("idx_scan")?,
                rows_fetched: row.try_get::<i64, _>("idx_tup_read")?,
                unused_since: None,
            });
        }

        Ok(index_stats)
    }

    async fn analyze_storage_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        // Check for tables with high bloat
        let bloated_tables = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                schemaname, relname AS tablename,
                n_dead_tup::float / NULLIF(n_live_tup, 0) as dead_ratio
            FROM pg_stat_user_tables
            WHERE n_live_tup > 0 AND n_dead_tup::float / NULLIF(n_live_tup, 0) > 0.2
            ORDER BY dead_ratio DESC
            LIMIT 10
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        for row in bloated_tables {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Storage,
                title: format!(
                    "Table {} has high dead tuple ratio",
                    row.try_get::<String, _>("tablename")?
                ),
                description: format!(
                    "Table {}.{} has {}% dead tuples, wasting disk space",
                    row.try_get::<String, _>("schemaname")?,
                    row.try_get::<String, _>("tablename")?,
                    (row.try_get::<f64, _>("dead_ratio")? * 100.0).round()
                ),
                recommendation: "Run VACUUM FULL to reclaim space".to_string(),
                affected_objects: vec![format!(
                    "{}.{}",
                    row.try_get::<String, _>("schemaname")?,
                    row.try_get::<String, _>("tablename")?
                )],
            });
        }

        // Add more storage issues checks
        Ok(())
    }

    async fn analyze_security_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        // Check for excessive privileges
        let excessive_privileges = conn.query_all(Statement::from_string(
            DbBackend::Postgres,
            r#"
            SELECT
                grantee, table_schema, table_name, privilege_type
            FROM information_schema.table_privileges
            WHERE grantee = 'PUBLIC' AND privilege_type IN ('INSERT', 'UPDATE', 'DELETE', 'TRUNCATE')
            "#,
        ))
            .await
            .map_err(AppError::Database)?;

        for row in excessive_privileges {
            issues.push(DatabaseIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Security,
                title: format!(
                    "Excessive {} privilege for PUBLIC on {}",
                    row.try_get::<String, _>("privilege_type")?,
                    row.try_get::<String, _>("table_name")?
                ),
                description: format!(
                    "Table {}.{} grants {} privilege to PUBLIC user",
                    row.try_get::<String, _>("table_schema")?,
                    row.try_get::<String, _>("table_name")?,
                    row.try_get::<String, _>("privilege_type")?
                ),
                recommendation: "Revoke excessive permissions and grant only to specific roles"
                    .to_string(),
                affected_objects: vec![format!(
                    "{}.{}",
                    row.try_get::<String, _>("table_schema")?,
                    row.try_get::<String, _>("table_name")?
                )],
            });
        }

        // Add more security issue checks
        Ok(())
    }

    async fn analyze_configuration_issues(
        &self,
        conn: &DatabaseConnection,
        issues: &mut Vec<DatabaseIssue>,
    ) -> Result<(), AppError> {
        // Check for suboptimal configuration settings
        let config_settings = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                name, setting, unit, context
            FROM pg_settings
            WHERE name IN (
                'shared_buffers', 'work_mem', 'maintenance_work_mem',
                'effective_cache_size', 'max_connections'
            )
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        // Very simple check for shared_buffers
        for row in config_settings {
            let setting_name = row.try_get::<String, _>("name")?;
            if setting_name == "shared_buffers" {
                let value = row
                    .try_get::<String, _>("setting")?
                    .parse::<i64>()
                    .unwrap_or(0);
                let unit = row.try_get::<String, _>("unit")?;

                // Simple check - should be at least 128MB for production
                if value < 128 && unit == "MB" {
                    issues.push(DatabaseIssue {
                        severity: IssueSeverity::Medium,
                        category: IssueCategory::Configuration,
                        title: "Shared buffers setting is too low".to_string(),
                        description: format!("shared_buffers is set to {}MB, which may be too low for optimal performance", value),
                        recommendation: "Consider increasing shared_buffers to at least 25% of system memory".to_string(),
                        affected_objects: vec!["postgresql.conf".to_string()],
                    });
                }
            }
        }

        // Add more configuration issue checks
        Ok(())
    }

    async fn get_slow_queries(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<SlowQuery>, AppError> {
        // Query for slow queries from pg_stat_statements
        let slow_queries = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                query,
                mean_exec_time as avg_execution_time_ms,
                calls as execution_count
            FROM pg_stat_statements
            WHERE mean_exec_time > 1000
              AND dbid = (SELECT oid FROM pg_database WHERE datname = current_database())
              AND userid = (SELECT oid FROM pg_roles WHERE rolname = current_user)
            ORDER BY mean_exec_time DESC
            LIMIT 10
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        let mut result = Vec::new();
        for row in slow_queries {
            result.push(SlowQuery {
                query: row.try_get::<String, _>("query")?,
                avg_execution_time_ms: row.try_get::<f64, _>("avg_execution_time_ms")?,
                execution_count: row.try_get::<i64, _>("execution_count")?,
                last_execution: None,
                query_plan: None, // Would require EXPLAIN ANALYZE which we'll omit here
            });
        }

        Ok(result)
    }

    async fn get_frequent_queries(
        &self,
        conn: &DatabaseConnection,
    ) -> Result<Vec<FrequentQuery>, AppError> {
        // Query for frequently executed queries
        let frequent_queries = conn
            .query_all(Statement::from_string(
                DbBackend::Postgres,
                r#"
            SELECT
                query,
                calls as execution_count,
                mean_exec_time as avg_execution_time_ms,
                total_exec_time as total_time_ms
            FROM pg_stat_statements
            WHERE dbid = (SELECT oid FROM pg_database WHERE datname = current_database())
              AND userid = (SELECT oid FROM pg_roles WHERE rolname = current_user)
            ORDER BY calls DESC
            LIMIT 10
            "#,
            ))
            .await
            .map_err(AppError::Database)?;

        let mut result = Vec::new();
        for row in frequent_queries {
            result.push(FrequentQuery {
                query: row.try_get::<String, _>("query")?,
                execution_count: row.try_get::<i64, _>("execution_count")?,
                avg_execution_time_ms: row.try_get::<f64, _>("avg_execution_time_ms")?,
                total_time_ms: row.try_get::<f64, _>("total_time_ms")?,
            });
        }

        Ok(result)
    }
}
