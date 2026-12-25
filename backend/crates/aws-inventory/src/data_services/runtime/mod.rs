//! Fixed, bounded screens on five-minute CloudWatch samples from inventory sync.
//! Thresholds are investigation prompts, never workload SLOs or savings estimates.
use super::{classify, Model, PILLARS};
use serde::Serialize;
use serde_json::Value;
pub mod inference;
mod rds;
mod services;

type Text = &'static str;
pub struct Metric {
    pub namespace: Text,
    pub name: Text,
    pub stat: Text,
    pub dimensions: Vec<(Text, String)>,
}
#[derive(Serialize)]
pub struct Diagnostic {
    pub pillar: Text,
    pub title: Text,
    pub status: Text,
    pub evidence: String,
    pub action: Text,
    pub metrics: Vec<Series>,
}
#[derive(Serialize)]
pub struct Series {
    pub name: Text,
    pub unit: Text,
    pub points: Vec<(i64, f64)>,
}

#[derive(Clone, Copy)]
enum Screen {
    Above(f64),
    Below(f64),
    Quiet(f64),
    Flag(Text, bool),
}
use Screen::*;
struct Probe {
    name: Text,
    stat: Text,
    unit: Text,
    screen: Screen,
}
fn probe(name: Text, stat: Text, unit: Text, screen: Screen) -> Probe {
    Probe {
        name,
        stat,
        unit,
        screen,
    }
}
fn flag(field: Text, expected: bool) -> Probe {
    probe(field, "", "", Flag(field, expected))
}
struct Check {
    title: Text,
    action: Text,
    probes: Vec<Probe>,
}
fn check(title: Text, action: Text, probes: Vec<Probe>) -> Check {
    Check {
        title,
        action,
        probes,
    }
}
fn checks(service: &str) -> Vec<Check> {
    match service {
        "mysql" | "postgres" => rds::checks(service),
        _ => services::checks(service),
    }
}

pub fn metrics(row: &Model) -> Vec<Metric> {
    let Some(service) = classify(row) else {
        return vec![];
    };
    let id = row.resource_id.clone();
    let (namespace, dimensions) = match service {
        "mysql" | "postgres" => ("AWS/RDS", vec![("DBInstanceIdentifier", id)]),
        "redis" | "s3" => {
            let (field, namespace, resource, scope) = if service == "redis" {
                (
                    "cache_node_id",
                    "AWS/ElastiCache",
                    "CacheClusterId",
                    "CacheNodeId",
                )
            } else {
                ("request_filter_id", "AWS/S3", "BucketName", "FilterId")
            };
            let Some(value) = row.resource_data[field].as_str().filter(|v| !v.is_empty()) else {
                return vec![];
            };
            (namespace, vec![(resource, id), (scope, value.to_string())])
        }
        "opensearch" => (
            "AWS/ES",
            vec![("DomainName", id), ("ClientId", row.account_id.clone())],
        ),
        "kafka" => {
            let Some(name) = row.name.as_ref().filter(|v| !v.is_empty()) else {
                return vec![];
            };
            ("AWS/Kafka", vec![("Cluster Name", name.clone())])
        }
        "kinesis" => ("AWS/Kinesis", vec![("StreamName", id)]),
        "sqs" => ("AWS/SQS", vec![("QueueName", id)]),
        "dynamodb" => ("AWS/DynamoDB", vec![("TableName", id)]),
        _ => return vec![],
    };
    let mut output = Vec::new();
    for p in checks(service).into_iter().flat_map(|c| c.probes) {
        if !p.stat.is_empty() && !output.iter().any(|m: &Metric| m.name == p.name) {
            output.push(Metric {
                namespace,
                name: p.name,
                stat: p.stat,
                dimensions: dimensions.clone(),
            });
        }
    }
    output
}

fn samples(data: &Value, p: &Probe, now: i64) -> Vec<(i64, f64)> {
    let Some(raw) = data["metric_samples"][p.name]
        .as_array()
        .filter(|r| r.len() <= 24)
    else {
        return vec![];
    };
    let mut points: Vec<_> = raw
        .iter()
        .filter_map(|v| {
            let t = v[0].as_i64()?;
            let value = v[1].as_f64()?;
            ((now - 86400..=now).contains(&t)
                && (0.0..=1e24).contains(&value)
                && (p.unit != "%" || value <= 100.))
                .then_some((t, value))
        })
        .collect();
    points.sort_by_key(|v| v.0);
    points.dedup_by_key(|v| v.0);
    points
}

fn evaluate(p: &Probe, data: &Value, now: i64, series: &mut Vec<Series>) -> (Text, String) {
    let name = p.name;
    if let Flag(field, expected) = p.screen {
        return match data[field].as_bool() {
            Some(value) => (
                if value == expected { "pass" } else { "review" },
                format!("{field} = {value}"),
            ),
            None => ("unknown", format!("{field} unavailable")),
        };
    }
    let points = samples(data, p, now);
    let n = if matches!(p.screen, Quiet(_)) { 12 } else { 3 };
    if points.last().is_some_and(|(t, _)| now - t > 900) {
        return ("stale", format!("{name} older than 15 minutes"));
    }
    if points.len() < n
        || points[points.len() - n..]
            .windows(2)
            .any(|w| w[1].0 - w[0].0 != 300)
    {
        return (
            "unknown",
            format!("{name} needs {n} consecutive five-minute samples"),
        );
    }
    let recent = &points[points.len() - n..];
    let (label, value, op, limit, review) = match p.screen {
        Above(limit) => {
            let max = recent.iter().map(|x| x.1).fold(0., f64::max);
            ("peak", max, ">", limit, max > limit)
        }
        Below(limit) => {
            let min = recent.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
            ("minimum", min, "<", limit, min < limit)
        }
        Quiet(limit) => {
            let max = recent.iter().map(|x| x.1).fold(0., f64::max);
            ("peak", max, "<", limit, max < limit)
        }
        Flag(..) => unreachable!(),
    };
    series.push(Series {
        name,
        unit: p.unit,
        points,
    });
    (
        if review { "review" } else { "pass" },
        format!(
            "{name} {} {label} {value:.4} {} over {} min (review {op} {limit})",
            p.stat,
            p.unit,
            n * 5
        ),
    )
}

pub(super) fn diagnose(row: &Model, service: &str, now: i64, stale: bool) -> Vec<Diagnostic> {
    checks(service)
        .into_iter()
        .zip(PILLARS)
        .map(|(c, pillar)| {
            let mut metrics = vec![];
            let mut evidence = vec![];
            let mut status = "pass";
            if stale {
                status = "stale";
                evidence.push("Refresh the inventory before investigating.".to_owned());
            } else {
                let order = ["pass", "unknown", "stale", "review"];
                for p in c.probes {
                    let (result, detail) = evaluate(&p, &row.resource_data, now, &mut metrics);
                    if order.iter().position(|x| *x == result)
                        > order.iter().position(|x| *x == status)
                    {
                        status = result;
                    }
                    evidence.push(detail);
                }
            }
            Diagnostic {
                pillar,
                title: c.title,
                status,
                evidence: evidence.join(" · "),
                action: c.action,
                metrics,
            }
        })
        .collect()
}
