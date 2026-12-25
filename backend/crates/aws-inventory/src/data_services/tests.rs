use super::*;
use serde_json::json;
use std::collections::HashSet;

const REDACTION_SENTINEL: &str = "private-marker-9bd7";

fn row(kind: &str, data: Value, time: DateTime<Utc>) -> Model {
    Model {
        id: Uuid::new_v4(),
        account_id: "123456789012".into(),
        region: "eu-west-1".into(),
        sync_id: None,
        profile: Some(REDACTION_SENTINEL.into()),
        resource_type: kind.into(),
        resource_id: "resource1".into(),
        arn: REDACTION_SENTINEL.into(),
        name: None,
        tags: json!({"secret":REDACTION_SENTINEL}),
        resource_data: data,
        created_at: time,
        updated_at: time,
        last_refreshed: time,
    }
}

#[test]
fn empty_inventory_is_a_catalog_not_a_clean_bill_of_health() {
    let output = serde_json::to_value(assess(&[], Utc::now())).unwrap();
    let services = output["services"].as_array().unwrap();
    assert_eq!(services.len(), 9);
    let mut codes = HashSet::new();
    for service in services {
        let checks = service["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 6);
        for (check, pillar) in checks.iter().zip(PILLARS) {
            assert!(codes.insert(check["code"].as_str().unwrap()));
            assert_eq!(check["pillar"], pillar);
            assert!(!check["action"].as_str().unwrap().is_empty());
        }
    }
    assert_eq!(output["resources"], json!([]));
    assert!(output["next"].is_null());
}

#[test]
fn isolates_engines_and_never_projects_unreviewed_config() {
    let now = Utc::now();
    let mut resources = vec![
        row(
            "RdsInstance",
            json!({"engine":"mysql","password":REDACTION_SENTINEL}),
            now,
        ),
        row("RdsInstance", json!({"engine":"postgres"}), now),
        row("ElasticacheCluster", json!({"engine":"redis"}), now),
        row("RdsInstance", json!({"engine":"oracle-ee"}), now),
        row("ElasticacheCluster", json!({"engine":"memcached"}), now),
        row("RdsInstance", json!({}), now),
    ];
    for kind in [
        "OpenSearchDomain",
        "MskCluster",
        "KinesisStream",
        "SqsQueue",
        "DynamoDbTable",
        "S3Bucket",
    ] {
        resources.push(row(kind, json!({}), now));
    }
    let report = assess(&resources, now);
    assert_eq!(report.unclassified, 3);
    assert_eq!(
        report
            .resources
            .iter()
            .map(|r| r.service)
            .collect::<Vec<_>>(),
        [
            "mysql",
            "postgres",
            "redis",
            "opensearch",
            "kafka",
            "kinesis",
            "sqs",
            "dynamodb",
            "s3"
        ]
    );
    for resource in &report.resources {
        assert_eq!(resource.results.len(), 6);
        assert!(resource
            .results
            .iter()
            .all(|r| r.status == "unknown" && r.evidence.is_none()));
    }
    assert!(!serde_json::to_string(&report)
        .unwrap()
        .contains(REDACTION_SENTINEL));
}

#[test]
fn blocks_old_and_future_evidence_and_resumes_from_last_returned_row() {
    let now = Utc::now();
    let mut rows: Vec<_> = (0..=PAGE_SIZE)
        .map(|_| row("S3Bucket", json!({"versioning_enabled":true}), now))
        .collect();
    rows[0].last_refreshed = now - chrono::Duration::hours(25);
    rows[1].last_refreshed = now + chrono::Duration::hours(1);
    let report = assess(&rows, now);
    assert_eq!(report.next, Some(rows[PAGE_SIZE - 1].id));
    assert_eq!(report.resources.len(), PAGE_SIZE);
    for r in &report.resources[..2] {
        assert!(r
            .results
            .iter()
            .all(|s| s.status == "stale" && s.evidence.is_none()));
    }
    assert!(report.resources[2]
        .results
        .iter()
        .any(|s| s.status == "pass"));
}

#[test]
fn rds_investigations_require_fresh_distinct_measurements_and_safe_output() {
    let now = Utc::now();
    for engine in ["mysql", "postgres"] {
        let points: Vec<_> = (1..=24)
            .map(|i| json!([now.timestamp() - i * 300, 91]))
            .collect();
        let mut db = row(
            "RdsInstance",
            json!({"engine":engine,"deletion_protection":false,
            "metric_samples":{"CPUUtilization":points,"secret":REDACTION_SENTINEL,
            "ReadLatency":[[now.timestamp(),0.2],[now.timestamp(),0.3]]}}),
            now,
        );
        let report = |db: &Model, time| {
            serde_json::to_value(assess(std::slice::from_ref(db), time)).unwrap()
        };
        let out = report(&db, now);
        let d = &out["resources"][0]["diagnostics"];
        assert_eq!(d.as_array().unwrap().len(), 6);
        assert_eq!(d[1]["status"], "review");
        assert_eq!(d[3]["status"], "review");
        assert!(!out.to_string().contains(REDACTION_SENTINEL));
        assert_eq!(
            report(&db, now + Duration::minutes(35))["resources"][0]["diagnostics"][3]["status"],
            "stale"
        );
        db.resource_data["metric_samples"]["CPUUtilization"] = json!([[now.timestamp(), 150]]);
        assert_eq!(
            report(&db, now)["resources"][0]["diagnostics"][3]["status"],
            "unknown"
        );
    }
}

#[test]
fn every_service_has_scoped_metrics_and_evidence_driven_investigations() {
    let now = Utc::now();
    for (kind, namespace, dim) in [
        ("ElasticacheCluster", "AWS/ElastiCache", "CacheNodeId"),
        ("OpenSearchDomain", "AWS/ES", "ClientId"),
        ("MskCluster", "AWS/Kafka", "Cluster Name"),
        ("KinesisStream", "AWS/Kinesis", "StreamName"),
        ("SqsQueue", "AWS/SQS", "QueueName"),
        ("DynamoDbTable", "AWS/DynamoDB", "TableName"),
        ("S3Bucket", "AWS/S3", "FilterId"),
    ] {
        let mut r = row(
            kind,
            json!({"engine":"redis","cache_node_id":"0001","request_filter_id":"all"}),
            now,
        );
        r.name = Some("msk-name".into());
        let specs = runtime::metrics(&r);
        assert!(specs.len() >= 4, "{kind}");
        let mut names = HashSet::new();
        for s in specs {
            assert_eq!(s.namespace, namespace);
            assert!(names.insert(s.name));
            assert!(s.dimensions.iter().any(|(k, v)| *k == dim && !v.is_empty()));
            let series: Vec<_> = (1..=24)
                .map(|i| json!([now.timestamp() - 300 * i, if i <= 3 { 70 } else { 1 }]))
                .collect();
            r.resource_data["metric_samples"][s.name] = json!(series);
        }
        let out = serde_json::to_value(assess(&[r], now)).unwrap();
        let resource = &out["resources"][0];
        assert_eq!(resource["diagnostics"].as_array().unwrap().len(), 6);
        assert!(
            resource["investigation"]["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["confidence"] == "Short baseline"),
            "{kind}"
        );
    }
    assert!(runtime::metrics(&row("S3Bucket", json!({}), now)).is_empty());
}
