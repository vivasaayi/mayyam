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
