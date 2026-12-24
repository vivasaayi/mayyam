// Fixed snapshot path, typed projection, no database credentials or live SQL in the API.
use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::io::Read;

const MAX: u64 = 2 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
struct Snapshot {
    schema: u8,
    site: String,
    captured: u64,
    version: String,
    uptime: u64,
    capacity: u32,
    connections: u32,
    active: u32,
    waiting: u32,
    ungranted: u32,
    idle_tx: u32,
    oldest: u64,
    bytes: u64,
    recovery: bool,
    replicas: u32,
    archive_mode: String,
    archived: u64,
    failed: u64,
    last_archived: Option<u64>,
    last_failed: Option<u64>,
    backup: Option<Backup>,
    databases: Vec<Database>,
    history: Vec<[u64; 5]>,
    diagnostics: Option<Diagnostics>,
}

#[derive(Deserialize, Serialize)]
struct Diagnostics {
    checks: Vec<Check>,
    fingerprints: Vec<Fingerprint>,
    reports: Vec<Report>,
    #[serde(default)]
    plans: Vec<Plan>,
    #[serde(default)]
    host: Vec<HostPoint>,
}

#[derive(Deserialize, Serialize)]
struct Plan {
    fingerprint: String,
    scope: String,
    shape: String,
    plan: String,
    recommendation: String,
    evidence: String,
}

#[derive(Deserialize, Serialize)]
struct HostPoint {
    captured: u64,
    cpu: Option<f64>,
    iowait: Option<f64>,
    memory: Option<f64>,
    disk: Option<f64>,
    load: Option<f64>,
}

#[derive(Deserialize, Serialize)]
struct Check {
    id: String,
    title: String,
    sql: String,
    scope: String,
    status: String,
    #[serde(deserialize_with = "project_rows")]
    rows: Vec<Row>,
}

type Row = std::collections::BTreeMap<String, String>;

// The collector returns metadata as strings to preserve 64-bit counters and IDs.
// Never forward additional columns (especially statement samples) from a newer collector.
fn project_rows<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Row>, D::Error> {
    let mut rows = Vec::<Row>::deserialize(input)?;
    let allowed = "capacity clients active idle_tx pid datname state wait_event_type wait_event age_s \
        waiter blocker statement_age_s stats_reset xact_commit xact_rollback blks_read blks_hit \
        temp_bytes temp_files deadlocks blk_read_time blk_write_time backend_type object context \
        reads read_bytes writes write_bytes read_time write_time evictions fsyncs schemaname relname \
        n_live_tup n_dead_tup n_mod_since_analyze last_autovacuum last_autoanalyze table_bytes \
        index_bytes total_bytes indexrelname idx_scan last_idx_scan bytes indisvalid slot_type \
        wal_status safe_wal_size retained_bytes archived_count failed_count last_archived_time \
        last_failed_time preload query_ids tracking installed dbid userid toplevel fingerprint stats_since \
        calls exec_ms mean_ms rows shared_blks_read shared_blks_hit temp_blks_written wal_bytes \
        temp_blks_read spill_bytes enabled digest_enabled variable_name variable_value engine \
        object_type object_schema object_name lock_type owner_thread_id schema_name digest first_seen \
        last_seen count_star total_s sum_errors sum_rows_examined sum_rows_sent sum_rows_affected \
        sum_no_index_used sum_no_good_index_used sum_select_full_join sum_created_tmp_tables \
        sum_created_tmp_disk_tables sum_sort_merge_passes sum_sort_rows count_read count_write \
        read_s write_s index_name count_fetch fetch_s table_schema table_name table_rows data_length \
        index_length data_free event_name";
    for row in &mut rows {
        row.retain(|name, _| {
            allowed
                .split_ascii_whitespace()
                .any(|column| name.eq_ignore_ascii_case(column))
        });
    }
    Ok(rows)
}

#[derive(Deserialize, Serialize)]
struct Fingerprint {
    key: String,
    engine: String,
    fingerprint: String,
    scope: String,
    points: Vec<(u64, u64, f64, f64)>,
    baseline: Option<f64>,
    regression: bool,
}

#[derive(Deserialize, Serialize)]
struct Report {
    captured: u64,
    severity: String,
    title: String,
    evidence: String,
    next: String,
    source: String,
    score: f64,
}

#[derive(Deserialize, Serialize)]
struct Backup {
    ok: bool,
    last: Option<u64>,
    full: Option<u64>,
    kind: Option<String>,
    count: u32,
}

#[derive(Deserialize, Serialize)]
struct Database {
    name: String,
    bytes: u64,
    connections: u32,
    active: u32,
    waiting: u32,
    deadlocks: u64,
    commits: u64,
    rollbacks: u64,
    temp_bytes: u64,
    cache: Option<f64>,
    details: Option<Catalog>,
}

#[derive(Deserialize, Serialize)]
struct Catalog {
    schemas: Vec<String>,
    extensions: Vec<[String; 2]>,
    tables: Vec<(String, String, i64, u64, u64)>,
    indexes: Vec<(String, String, String, u64, bool)>,
    foreign_keys: Vec<[String; 4]>,
    truncated: bool,
}

fn decode(reader: impl Read, site: &str) -> Option<Snapshot> {
    let mut bytes = Vec::new();
    reader.take(MAX + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX {
        return None;
    }
    let sample: Snapshot = serde_json::from_slice(&bytes).ok()?;
    (sample.schema == 1 && sample.site == site && sample.history.len() <= 2016).then_some(sample)
}

async fn inventory() -> HttpResponse {
    let result = web::block(|| {
        let site = std::env::var("MAYYAM_DEPLOYMENT").ok()?;
        let file = std::fs::File::open("/run/postgres-inventory/snapshot.json").ok()?;
        decode(file, &site)
    })
    .await;
    match result {
        Ok(Some(sample)) => HttpResponse::Ok()
            .insert_header(("Cache-Control", "private, no-store"))
            .json(sample),
        _ => HttpResponse::ServiceUnavailable()
            .insert_header(("Cache-Control", "no-store"))
            .finish(),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    if matches!(
        std::env::var("MAYYAM_DEPLOYMENT").as_deref(),
        Ok("staging" | "production")
    ) {
        cfg.route("/api/postgres/inventory", web::get().to(inventory));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_diagnostic_metadata_without_unreviewed_fields() {
        let raw = serde_json::json!({
            "checks":[{"id":"PG01","title":"Clients","sql":"SELECT 1","scope":"cluster",
                "status":"ok","rows":[{"clients":"1","query":"secret"}],"secret":"ignored"}],
            "reports":[], "fingerprints":[], "secret":"ignored",
            "host":[{"captured":1,"load":0.2,"cpu":null,"secret":"secret"}],
            "plans":[{"fingerprint":"PG01","scope":"cluster","shape":"clients","plan":"Aggregate",
                      "recommendation":"","evidence":"estimated","query":"secret"}],
            "ticks":[123]
        });
        let value: Diagnostics = serde_json::from_value(raw).unwrap();
        let data = serde_json::to_value(value).unwrap();
        assert_eq!(data["checks"][0]["rows"][0]["clients"], "1");
        assert_eq!(data["host"][0]["load"], 0.2);
        assert_eq!(data["plans"][0]["plan"], "Aggregate");
        assert!(data.get("ticks").is_none());
        assert!(!data.to_string().contains("secret"));
    }
}
