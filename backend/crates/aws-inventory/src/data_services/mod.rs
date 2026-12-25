//! Six AWS Well-Architected perspectives, with explicit evidence coverage.
//! These are individual screening checks, not a compliance or workload score.
pub mod runtime;
mod storage;
mod streams;
#[cfg(test)]
mod tests;

use crate::aws_resource::Model;
use chrono::{DateTime, Duration, Utc};
use mayyam_posture::DEFAULT_STALE_AFTER_HOURS;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

pub const PAGE_SIZE: usize = 100;
const PILLARS: [&str; 6] = [
    "Operational excellence",
    "Security",
    "Reliability",
    "Performance efficiency",
    "Cost optimization",
    "Sustainability",
];

struct Signal {
    good: bool,
    evidence: String,
}

impl Signal {
    fn new(good: bool, evidence: impl Into<String>) -> Self {
        Self {
            good,
            evidence: evidence.into(),
        }
    }
}

#[derive(Clone, Copy)]
struct Rule {
    code: &'static str,
    title: &'static str,
    action: &'static str,
    evaluate: fn(&Value) -> Option<Signal>,
}

const CATALOG: [(&str, &str, &[Rule; 6]); 9] = [
    ("mysql", "MySQL · RDS", &storage::MYSQL),
    ("postgres", "PostgreSQL · RDS", &storage::POSTGRES),
    ("redis", "Redis · ElastiCache", &storage::REDIS),
    ("opensearch", "OpenSearch", &storage::OPENSEARCH),
    ("kafka", "Kafka · MSK", &streams::KAFKA),
    ("kinesis", "Kinesis Data Streams", &streams::KINESIS),
    ("sqs", "SQS", &streams::SQS),
    ("dynamodb", "DynamoDB", &streams::DYNAMODB),
    ("s3", "S3", &storage::S3),
];

fn classify(row: &Model) -> Option<&'static str> {
    let engine = || row.resource_data.get("engine")?.as_str();
    Some(match row.resource_type.as_str() {
        "RdsInstance" => match engine()? {
            "mysql" => "mysql",
            "postgres" => "postgres",
            _ => return None,
        },
        "ElasticacheCluster" if engine()? == "redis" => "redis",
        "OpenSearchDomain" => "opensearch",
        "MskCluster" => "kafka",
        "KinesisStream" => "kinesis",
        "SqsQueue" => "sqs",
        "DynamoDbTable" => "dynamodb",
        "S3Bucket" => "s3",
        _ => return None,
    })
}

#[derive(Serialize)]
pub struct Assessment<'a> {
    evaluated_at: DateTime<Utc>,
    stale_after_hours: i64,
    next: Option<Uuid>,
    unclassified: usize,
    services: Vec<Service>,
    resources: Vec<AssessmentRow<'a>>,
}

#[derive(Serialize)]
struct Service {
    id: &'static str,
    name: &'static str,
    checks: Vec<Check>,
}

#[derive(Serialize)]
struct Check {
    code: &'static str,
    pillar: &'static str,
    title: &'static str,
    action: &'static str,
}

#[derive(Serialize)]
struct AssessmentRow<'a> {
    id: Uuid,
    account_id: &'a str,
    region: &'a str,
    resource_id: &'a str,
    service: &'static str,
    refreshed_at: DateTime<Utc>,
    diagnostics: Vec<runtime::Diagnostic>,
    investigation: Option<runtime::inference::Investigation>,
    results: Vec<Outcome>,
}

#[derive(Serialize)]
struct Outcome {
    code: &'static str,
    status: &'static str,
    evidence: Option<String>,
}

impl Rule {
    fn check(&self, data: &Value, stale: bool) -> Outcome {
        let (status, evidence) = if stale {
            ("stale", None)
        } else {
            match (self.evaluate)(data) {
                Some(signal) => (
                    if signal.good { "pass" } else { "review" },
                    Some(signal.evidence),
                ),
                None => ("unknown", None),
            }
        };
        Outcome {
            code: self.code,
            status,
            evidence,
        }
    }
}

/// Caller supplies ascending IDs with one lookahead. Advance even if every
/// row on the current page has an unsupported or missing engine.
pub fn assess(rows: &[Model], now: DateTime<Utc>) -> Assessment<'_> {
    let services = CATALOG
        .iter()
        .map(|&(id, name, rules)| Service {
            id,
            name,
            checks: rules
                .iter()
                .zip(PILLARS)
                .map(|(rule, pillar)| Check {
                    code: rule.code,
                    pillar,
                    title: rule.title,
                    action: rule.action,
                })
                .collect(),
        })
        .collect();
    let page = &rows[..rows.len().min(PAGE_SIZE)];
    let resources: Vec<_> = page
        .iter()
        .filter_map(|row| {
            let service = classify(row)?;
            let rules = CATALOG.iter().find(|s| s.0 == service)?.2;
            let age = now - row.last_refreshed;
            let stale = age > Duration::hours(DEFAULT_STALE_AFTER_HOURS) || age < Duration::zero();
            let diagnostics = runtime::diagnose(row, service, now.timestamp(), stale);
            Some(AssessmentRow {
                investigation: runtime::inference::investigate(&diagnostics),
                diagnostics,
                id: row.id,
                service,
                account_id: &row.account_id,
                region: &row.region,
                resource_id: &row.resource_id,
                refreshed_at: row.last_refreshed,
                results: rules
                    .iter()
                    .map(|rule| rule.check(&row.resource_data, stale))
                    .collect(),
            })
        })
        .collect();
    Assessment {
        evaluated_at: now,
        stale_after_hours: DEFAULT_STALE_AFTER_HOURS,
        next: (rows.len() > PAGE_SIZE).then(|| rows[PAGE_SIZE - 1].id),
        unclassified: page.len() - resources.len(),
        services,
        resources,
    }
}
