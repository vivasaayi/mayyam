// Only measured scalars may cross the provider boundary. No SQL, names or labels.
use crate::{models::database::ConnectionStats, utils::database::probe};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement};
use serde::Serialize;

#[derive(Serialize)]
pub struct Evidence {
    current_connections: i32,
    max_connections: i32,
    session_tls: bool,
    full_scans: Option<i64>,
    indexed_reads: Option<i64>,
}

impl Evidence {
    fn new(stats: &ConnectionStats, counters: Option<(i64, i64)>) -> Self {
        Self {
            current_connections: stats.current_connections,
            max_connections: stats.max_connections,
            session_tls: stats.ssl_in_use,
            full_scans: counters.map(|c| c.0),
            indexed_reads: counters.map(|c| c.1),
        }
    }

    pub fn summary(&self) -> String {
        let mut lines = vec![format!(
            "### Measured evidence\n\n- Connections in use: {}/{}.",
            self.current_connections, self.max_connections
        )];
        if self.max_connections > 0
            && i64::from(self.current_connections) * 10 >= i64::from(self.max_connections) * 9
        {
            lines.push("- At least 90% of connection capacity is in use. Check pool limits and idle sessions before changing server limits.".into());
        }
        lines.push(if self.session_tls { "- The sampled session uses TLS." } else { "- The sampled session is unencrypted. Check the server certificate and client TLS policy." }.into());
        match (self.full_scans, self.indexed_reads) {
            (Some(scans),Some(reads)) => lines.push(format!("- Cumulative scan counter: {scans}. Indexed access counter: {reads}. Compare changes over time and inspect query plans before changing indexes.")),
            _ => lines.push("- Scan counters unavailable. Check monitoring permissions and instrumentation.".into()),
        }
        lines.join("\n")
    }
}

pub async fn collect(conn: &DatabaseConnection) -> Result<Evidence, DbErr> {
    let stats = probe::stats(conn).await?;
    let counters = scan_counters(conn).await.ok();
    Ok(Evidence::new(&stats, counters))
}

async fn scan_counters(conn: &DatabaseConnection) -> Result<(i64, i64), DbErr> {
    let sql = match conn.get_database_backend() {
        DbBackend::Postgres => "SELECT SUM(seq_scan)::bigint AS scans, SUM(idx_scan)::bigint AS reads_count FROM pg_stat_user_tables",
        DbBackend::MySql => "SELECT CAST(SUM(CASE WHEN INDEX_NAME IS NULL THEN COUNT_FETCH ELSE 0 END) AS SIGNED) AS scans,
          CAST(SUM(CASE WHEN INDEX_NAME IS NOT NULL THEN COUNT_FETCH ELSE 0 END) AS SIGNED) AS reads_count
          FROM performance_schema.table_io_waits_summary_by_index_usage WHERE OBJECT_SCHEMA = DATABASE()",
        _ => return Err(DbErr::Custom("Unsupported database".into())),
    };
    let row = conn
        .query_one_raw(Statement::from_string(
            conn.get_database_backend(),
            sql.to_owned(),
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("Missing scan counters".into()))?;
    Ok((row.try_get("", "scans")?, row.try_get("", "reads_count")?))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_capacity_pressure_without_exporting_identifiers() {
        let stats = ConnectionStats {
            max_connections: 100,
            current_connections: 91,
            ssl_in_use: false,
            server_version: "synthetic-secret".into(),
            server_encoding: "synthetic-secret".into(),
        };
        let evidence = Evidence::new(&stats, Some((5, 2)));
        assert!(evidence.summary().contains("91/100"));
        assert!(evidence.summary().contains("90%"));
        assert!(!serde_json::to_string(&evidence)
            .unwrap()
            .contains("synthetic-secret"));
        assert!(Evidence::new(&stats, None)
            .summary()
            .contains("unavailable"));
    }
}
