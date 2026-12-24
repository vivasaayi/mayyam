// Only the authenticated, active gateway owner may read the mounted host sample.
use actix_web::{web, HttpResponse};
use serde::{Deserialize, Serialize};
use std::io::Read;

const LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
struct Snapshot {
    schema: u8,
    captured: chrono::DateTime<chrono::Utc>,
    sections: Sections,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", content = "data", rename_all = "lowercase")]
enum Section<T> {
    Ok(T),
    Timeout,
    Invalid,
    Unavailable,
}

#[derive(Deserialize, Serialize)]
struct Sections {
    host: Section<Host>,
    memory: Section<Memory>,
    root: Section<Disk>,
    disks: Section<Vec<(String, u64, String)>>,
    interfaces: Section<Vec<(String, String, u64)>>,
    services: Section<Vec<[String; 4]>>,
    startup: Section<Vec<[String; 2]>>,
    listeners: Section<Vec<(String, u16, String, String)>>,
    packages: Section<Vec<[String; 2]>>,
    containers: Section<Vec<[String; 3]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reboot: Option<Section<Vec<[String; 1]>>>,
}

#[derive(Deserialize, Serialize)]
struct Host {
    os: String,
    kernel: String,
    architecture: String,
    cpus: u32,
    uptime_seconds: u64,
    load: [f64; 3],
    reboot_marker: bool,
}

#[derive(Deserialize, Serialize)]
#[allow(non_snake_case)]
struct Memory {
    MemTotal: u64,
    MemAvailable: u64,
    SwapTotal: u64,
    SwapFree: u64,
}

#[derive(Deserialize, Serialize)]
struct Disk {
    total: u64,
    used: u64,
    available: u64,
    inodes: u64,
    free_inodes: u64,
}

fn decode(reader: impl Read) -> Option<Snapshot> {
    let mut bytes = Vec::new();
    reader.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let sample: Snapshot = serde_json::from_slice(&bytes).ok()?;
    (sample.schema == 1).then_some(sample)
}

async fn inventory() -> HttpResponse {
    let sample = web::block(|| {
        std::fs::File::open("/run/linux-inventory/inventory.json")
            .ok()
            .and_then(decode)
    })
    .await;
    match sample {
        Ok(Some(value)) => HttpResponse::Ok()
            .insert_header(("Cache-Control", "private, no-store"))
            .json(value),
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
        cfg.route("/api/linux/inventory", web::get().to(inventory));
    }
}

#[test]
fn rejects_truncated_or_oversized_input() {
    assert!(decode(&b"{"[..]).is_none());
    assert!(decode(std::io::repeat(b' ')).is_none());
}
