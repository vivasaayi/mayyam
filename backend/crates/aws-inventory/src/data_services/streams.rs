//! Review thresholds are triage prompts. No utilization, savings or carbon
//! claims are inferred from capacity settings alone.
use super::{Rule, Signal};
use serde_json::Value;

fn active(value: &Value, transitional: &[&str]) -> Option<Signal> {
    let state = value.as_str()?;
    if state != "ACTIVE" && !transitional.contains(&state) {
        return None;
    }
    Some(Signal::new(state == "ACTIVE", format!("State {state}")))
}

fn monitoring(v: &Value) -> Option<&str> {
    match v["enhanced_monitoring"].as_str()? {
        tier @ ("DEFAULT" | "PER_BROKER" | "PER_TOPIC_PER_BROKER" | "PER_TOPIC_PER_PARTITION") => {
            Some(tier)
        }
        _ => None,
    }
}

pub(super) const KAFKA: [Rule; 6] = [
    Rule {
        code: "MSK_LOG_DESTINATION",
        title: "Broker logs to CloudWatch or S3",
        action: "Check broker log delivery to CloudWatch or S3. Verify alternate sinks before enabling duplicate delivery.",
        evaluate: |v| {
            let cw = v["cloudwatch_logs_enabled"].as_bool();
            let s3 = v["s3_logs_enabled"].as_bool();
            let enabled = match (cw, s3) {
                (Some(true), _) | (_, Some(true)) => true,
                (Some(false), Some(false)) => false,
                _ => return None,
            };
            Some(Signal::new(enabled, format!("CloudWatch or S3 broker logs enabled: {enabled}")))
        },
    },
    Rule {
        code: "MSK_AUTH",
        title: "Authenticated client connections",
        action: "Verify client authentication and migrate anonymous connections to an authorized identity before disabling them.",
        evaluate: |v| {
            if v["serverless"].as_bool()? {
                let iam = v["sasl_iam_enabled"].as_bool()?;
                return Some(Signal::new(iam, format!("Serverless IAM enabled: {iam}")));
            }
            let anonymous = v["unauthenticated_enabled"].as_bool()?;
            Some(Signal::new(!anonymous, format!("Unauthenticated clients enabled: {anonymous}")))
        },
    },
    Rule {
        code: "MSK_STATE",
        title: "Active Kafka cluster",
        action: "Inspect the latest MSK operation, planned maintenance and offline partitions before intervening.",
        evaluate: |v| active(&v["state"], &["CREATING","DELETING","FAILED","HEALING","MAINTENANCE","REBOOTING_BROKER","UPDATING"]),
    },
    Rule {
        code: "MSK_BROKER_METRICS",
        title: "Enhanced broker monitoring",
        action: "Check if the current monitoring level can isolate a slow broker. Compare broker latency and consumer lag before scaling.",
        evaluate: |v| {
            let level = monitoring(v)?;
            Some(Signal::new(level != "DEFAULT", format!("Monitoring level {level}")))
        },
    },
    Rule {
        code: "MSK_PARTITION_METRIC_COST",
        title: "Partition metric volume",
        action: "Verify that per-partition metrics support active alerts. Compare metric cardinality and spend with coarser tiers.",
        evaluate: |v| {
            let level = monitoring(v)?;
            Some(Signal::new(level != "PER_TOPIC_PER_PARTITION", format!("Monitoring level {level}")))
        },
    },
    Rule {
        code: "MSK_STORAGE",
        title: "Broker storage footprint",
        action: "Review allocations above 3,000 GB against peak disk use, topic retention and replica recovery headroom.",
        evaluate: |v| {
            if v["serverless"].as_bool()? { return None; }
            let brokers = v["number_of_broker_nodes"].as_u64()?;
            let size = v["storage_per_broker_gb"].as_u64()?;
            let total = size.checked_mul(brokers)?;
            if total == 0 { return None; }
            Some(Signal::new(total <= 3000, format!("{brokers} brokers × {size} GB = {total} GB allocated")))
        },
    },
];

pub(super) const KINESIS: [Rule; 6] = [
    Rule {
        code: "KDS_MONITORING",
        title: "Shard-level monitoring",
        action: "Confirm shard-level metrics cover hot partitions and throttling. Enable only the metrics required for investigations.",
        evaluate: |v| {
            let enabled = v["enhanced_monitoring"].as_bool()?;
            Some(Signal::new(enabled, format!("Enhanced monitoring enabled: {enabled}")))
        },
    },
    Rule {
        code: "KDS_ENCRYPTION",
        title: "Stream encryption",
        action: "Check server-side encryption and test KMS access for both producers and consumers before enabling it.",
        evaluate: |v| match v["encryption_type"].as_str()? {
            "KMS" => Some(Signal::new(true, "KMS encryption".to_string())),
            "NONE" => Some(Signal::new(false, "Encryption disabled".to_string())),
            _ => None,
        },
    },
    Rule {
        code: "KDS_STATE",
        title: "Active data stream",
        action: "Check resharding activity, producer failures and consumer checkpoint progress against the replay window.",
        evaluate: |v| active(&v["stream_status"], &["CREATING","UPDATING","DELETING"]),
    },
    Rule {
        code: "KDS_OPEN_SHARDS",
        title: "Open shard availability",
        action: "Confirm open shards and inspect write throttles and iterator age. A count alone cannot establish throughput headroom.",
        evaluate: |v| {
            let shards = v["open_shard_count"].as_u64()?;
            Some(Signal::new(shards > 0, format!("{shards} open shards")))
        },
    },
    Rule {
        code: "KDS_SHARD_BUDGET",
        title: "Provisioned shard footprint",
        action: "For more than 10 provisioned shards, compare peak writes, read fan-out and shard-hour costs with on-demand pricing.",
        evaluate: |v| {
            if v["stream_mode"].as_str()? != "PROVISIONED" { return None; }
            let n = v["open_shard_count"].as_u64()?;
            if n == 0 { return None; }
            Some(Signal::new(n <= 10, format!("{n} provisioned open shards")))
        },
    },
    Rule {
        code: "KDS_RETENTION",
        title: "Extended stream retention",
        action: "For retention beyond seven days, validate replay and recovery requirements before changing the retention window.",
        evaluate: |v| {
            let hours = v["retention_period_hours"].as_u64()?;
            if !(24..=8760).contains(&hours) { return None; }
            Some(Signal::new(hours <= 168, format!("{hours} hours retained")))
        },
    },
];

pub(super) const SQS: [Rule; 6] = [
    Rule {
        code: "SQS_BACKLOG",
        title: "Visible message backlog",
        action: "For over 1,000 visible messages, compare oldest-message age, send rate and consumer completion rate with the normal baseline.",
        evaluate: |v| {
            let n = v["approximate_number_of_messages"].as_u64()?;
            Some(Signal::new(n <= 1000, format!("Approximately {n} visible messages")))
        },
    },
    Rule {
        code: "SQS_ENCRYPTION",
        title: "Queue encryption",
        action: "Verify SSE-SQS or SSE-KMS on the source and dead-letter queues. Test key permissions for consumers.",
        evaluate: |v| {
            if let Some(key) = v.get("kms_master_key_id") {
                if key.as_str()?.trim().is_empty() { return None; }
                return Some(Signal::new(true, "KMS key configured".to_string()));
            }
            let sse = v["sqs_managed_sse_enabled"].as_bool()?;
            Some(Signal::new(sse, format!("SQS-managed encryption enabled: {sse}, no KMS key recorded")))
        },
    },
    Rule {
        code: "SQS_REDRIVE",
        title: "Dead-letter routing",
        action: "Verify the redrive target, retry budget and dead-letter alarms. Check whether this queue is itself a dead-letter queue.",
        evaluate: |v| {
            let configured = v["redrive_enabled"].as_bool()?;
            Some(Signal::new(configured, format!("Redrive policy present: {configured}")))
        },
    },
    Rule {
        code: "SQS_VISIBILITY",
        title: "Consumer visibility window",
        action: "Compare visibility timeout with high-percentile processing time. A zero default can allow immediate duplicate delivery.",
        evaluate: |v| {
            let seconds = v["visibility_timeout"].as_u64()?;
            if seconds > 43200 { return None; }
            Some(Signal::new(seconds > 0, format!("Queue visibility timeout {seconds} s")))
        },
    },
    Rule {
        code: "SQS_LONG_POLL",
        title: "Default long polling",
        action: "Check client wait-time overrides and empty receives before tuning the queue default to reduce unnecessary requests.",
        evaluate: |v| {
            let seconds = v["receive_message_wait_time_seconds"].as_u64()?;
            if seconds > 20 { return None; }
            Some(Signal::new(seconds > 0, format!("Default receive wait {seconds} s")))
        },
    },
    Rule {
        code: "SQS_RETENTION",
        title: "Message retention footprint",
        action: "Review windows longer than four days against recovery needs. Check oldest message age before shortening retention.",
        evaluate: |v| {
            let seconds = v["message_retention_period"].as_u64()?;
            if !(60..=1209600).contains(&seconds) { return None; }
            Some(Signal::new(seconds <= 345600, format!("Retention period {seconds} s")))
        },
    },
];

pub(super) const DYNAMODB: [Rule; 6] = [
    Rule {
        code: "DDB_TABLE_STATE",
        title: "Active table",
        action: "Check table transitions, recent deployments and any inaccessible encryption credentials.",
        evaluate: |v| active(&v["status"], &["ARCHIVED","ARCHIVING","CREATING","DELETING","INACCESSIBLE_ENCRYPTION_CREDENTIALS","REPLICATION_NOT_AUTHORIZED","UPDATING"]),
    },
    Rule {
        code: "DDB_SSE_STATE",
        title: "Server-side encryption status",
        action: "Inspect the encryption status and key-access events. Confirm key ownership requirements separately.",
        evaluate: |v| {
            let status = v["sse_description"]["status"].as_str()?;
            match status {
                "ENABLED"|"ENABLING"|"DISABLED"|"DISABLING"|"UPDATING" => Some(Signal::new(status == "ENABLED", format!("SSE status {status}"))),
                _ => None,
            }
        },
    },
    Rule {
        code: "DDB_DELETION_PROTECTION",
        title: "Accidental deletion protection",
        action: "Verify deletion protection on persistent tables and test point-in-time restore independently.",
        evaluate: |v| {
            let enabled = v["deletion_protection_enabled"].as_bool()?;
            Some(Signal::new(enabled, format!("Deletion protection enabled: {enabled}")))
        },
    },
    Rule {
        code: "DDB_GSI_STATE",
        title: "Secondary index availability",
        action: "Inspect index backfills and throttled writes. Confirm query paths can use their target indexes.",
        evaluate: |v| {
            let n = v["non_active_gsi_count"].as_u64()?;
            Some(Signal::new(n == 0, format!("{n} global secondary indexes outside ACTIVE")))
        },
    },
    Rule {
        code: "DDB_IDLE_CAPACITY",
        title: "Provisioned capacity on empty tables",
        action: "Check consumed capacity and recent writes before changing billing mode. Item counts can lag behind writes.",
        evaluate: |v| {
            if v["billing_mode"].as_str()? != "PROVISIONED" { return None; }
            let r = v["provisioned_throughput"]["read_capacity_units"].as_u64()?;
            let w = v["provisioned_throughput"]["write_capacity_units"].as_u64()?;
            if r == 0 || w == 0 { return None; }
            let n = v["item_count"].as_u64()?;
            Some(Signal::new(n > 0, format!("{n} estimated items, {r} RCU and {w} WCU provisioned")))
        },
    },
    Rule {
        code: "DDB_ITEM_SIZE",
        title: "Average storage per item",
        action: "Above 4 KiB per item, sample payload sizes and review large attributes, projections and expiry policies.",
        evaluate: |v| {
            let count = v["item_count"].as_u64()?;
            let bytes = v["table_size_bytes"].as_u64()?;
            if bytes == 0 || count == 0 { return None; }
            let small = u128::from(bytes) <= 4096 * u128::from(count);
            Some(Signal::new(small, format!("Approximately {} bytes per item across {count} items", bytes/count)))
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_streaming_checks_distinguish_evidence_from_gaps() {
        for (rules, observed, review) in [
            (
                KAFKA,
                json!({"cloudwatch_logs_enabled":true,"unauthenticated_enabled":false,
                "state":"ACTIVE","enhanced_monitoring":"PER_BROKER","serverless":false,
                "number_of_broker_nodes":3,"storage_per_broker_gb":100}),
                json!({"cloudwatch_logs_enabled":false,"s3_logs_enabled":false,
                "unauthenticated_enabled":true,"state":"FAILED","enhanced_monitoring":"PER_TOPIC_PER_PARTITION",
                "serverless":false,"number_of_broker_nodes":2,"storage_per_broker_gb":4000}),
            ),
            (
                KINESIS,
                json!({"enhanced_monitoring":true,"encryption_type":"KMS",
                "stream_status":"ACTIVE","open_shard_count":4,"stream_mode":"PROVISIONED","retention_period_hours":48}),
                json!({"enhanced_monitoring":false,"encryption_type":"NONE",
                "stream_status":"DELETING","open_shard_count":0,"stream_mode":"PROVISIONED","retention_period_hours":360}),
            ),
            (
                SQS,
                json!({"approximate_number_of_messages":0,"sqs_managed_sse_enabled":true,
                "redrive_enabled":true,"visibility_timeout":30,"receive_message_wait_time_seconds":20,
                "message_retention_period":86400}),
                json!({"approximate_number_of_messages":10001,"sqs_managed_sse_enabled":false,
                "redrive_enabled":false,"visibility_timeout":0,"receive_message_wait_time_seconds":0,
                "message_retention_period":604800}),
            ),
            (
                DYNAMODB,
                json!({"status":"ACTIVE","sse_description":{"status":"ENABLED"},
                "deletion_protection_enabled":true,"non_active_gsi_count":0,
                "billing_mode":"PROVISIONED","provisioned_throughput":{"read_capacity_units":5,"write_capacity_units":5},
                "item_count":10,"table_size_bytes":5120}),
                json!({"status":"DELETING","sse_description":{"status":"DISABLED"},
                "deletion_protection_enabled":false,"non_active_gsi_count":2,"billing_mode":"PROVISIONED",
                "provisioned_throughput":{"read_capacity_units":1,"write_capacity_units":2},
                "item_count":0,"table_size_bytes":0}),
            ),
        ] {
            for rule in rules {
                assert!((rule.evaluate)(&json!({})).is_none(), "{}", rule.code);
                assert!((rule.evaluate)(&observed).unwrap().good, "{}", rule.code);
                // Individual recommendations may need different evidence.
                let mut sample = review.clone();
                if rule.code == "MSK_BROKER_METRICS" {
                    sample["enhanced_monitoring"] = json!("DEFAULT");
                }
                if rule.code == "DDB_ITEM_SIZE" {
                    sample["item_count"] = json!(1);
                    sample["table_size_bytes"] = json!(8192);
                }
                if rule.code == "KDS_SHARD_BUDGET" {
                    sample["open_shard_count"] = json!(64);
                }
                assert!(!(rule.evaluate)(&sample).unwrap().good, "{}", rule.code);
            }
        }
    }

    #[test]
    fn reject_malformed_or_inapplicable_evidence() {
        for (rule, sample) in [
            (&KAFKA[0], json!({"s3_logs_enabled":false})),
            (
                &KAFKA[5],
                json!({"serverless":false,"number_of_broker_nodes":u64::MAX,"storage_per_broker_gb":100}),
            ),
            (&KINESIS[1], json!({"encryption_type":"sensitive"})),
            (
                &KINESIS[4],
                json!({"stream_mode":"ON_DEMAND","open_shard_count":100}),
            ),
            (&SQS[4], json!({"receive_message_wait_time_seconds":21})),
            (&SQS[5], json!({"message_retention_period":-1})),
            (
                &DYNAMODB[1],
                json!({"sse_description":{"status":"unknown"}}),
            ),
            (&DYNAMODB[5], json!({"item_count":0,"table_size_bytes":0})),
        ] {
            assert!((rule.evaluate)(&sample).is_none(), "{}", rule.code);
        }
        let encrypted = (SQS[1].evaluate)(&json!({"kms_master_key_id":"secret"})).unwrap();
        assert!(encrypted.good && !encrypted.evidence.contains("secret"));
    }
}
