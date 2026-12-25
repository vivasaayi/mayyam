use super::{Rule, Signal};
use serde_json::Value;

// Compare only recognized families. A family match is a configuration signal,
// never a measured energy reduction or an instruction to change hardware.
fn family(resource: &Value, path: &str, prefix: &str) -> Option<&'static str> {
    let mut parts = resource
        .pointer(path)?
        .as_str()?
        .strip_prefix(prefix)?
        .split('.');
    let family = parts.next()?;
    if !matches!(
        parts.next()?,
        "micro"
            | "small"
            | "medium"
            | "large"
            | "xlarge"
            | "2xlarge"
            | "4xlarge"
            | "8xlarge"
            | "12xlarge"
            | "16xlarge"
            | "24xlarge"
            | "32xlarge"
            | "48xlarge"
    ) {
        return None;
    }
    if prefix.is_empty() && parts.next()? != "search" {
        return None;
    }
    if parts.next().is_some() {
        return None;
    }
    match family {
        "t4g" => Some("burstable Arm"),
        "t2" | "t3" => Some("burstable x86"),
        "m6g" | "m7g" | "m8g" | "r6g" | "r6gd" | "r7g" | "r8g" | "c6g" | "c7g" | "i4g" => {
            Some("Arm")
        }
        "m4" | "m5" | "m6i" | "m7i" | "r4" | "r5" | "r6i" | "r7i" | "c4" | "c5" | "i3" => {
            Some("x86")
        }
        _ => None,
    }
}

fn efficiency(v: &Value, path: &str, prefix: &str) -> Option<Signal> {
    let kind = family(v, path, prefix)?;
    Some(Signal::new(
        kind.ends_with("Arm"),
        format!("Processor family · {kind}"),
    ))
}

fn steady(v: &Value, path: &str, prefix: &str) -> Option<Signal> {
    let kind = family(v, path, prefix)?;
    Some(Signal::new(
        !kind.starts_with("burstable"),
        format!("Instance family · {kind}"),
    ))
}

fn storage(v: &Value, path: &str) -> Option<Signal> {
    let class = match v.pointer(path)?.as_str()? {
        "gp2" => "gp2",
        "gp3" => "gp3",
        _ => return None,
    };
    Some(Signal::new(
        class == "gp3",
        format!("General purpose storage · {class}"),
    ))
}

fn encrypted(rest: &Value, transit: &Value) -> Option<Signal> {
    let (rest, transit) = (rest.as_bool()?, transit.as_bool()?);
    Some(Signal::new(
        rest && transit,
        format!("Encryption at rest {rest} · in transit {transit}"),
    ))
}

const EFFICIENCY: &str = "Identify the instance family. Benchmark a compatible Graviton alternative against the current workload at equal throughput. Compare resource use per request.";
const STORAGE: &str = "Check the volume class. For gp2, compare gp3 pricing, throughput and IOPS in the same region. Review other volume types separately.";

const fn rds(codes: [&'static str; 6], performance: &'static str) -> [Rule; 6] {
    [
        Rule {
            code: codes[0],
            title: "Instance available",
            action: "Collect the instance status. Check recent events and scheduled maintenance before responding to a state change.",
            evaluate: |v| {
                let status = match v.get("status")?.as_str()? {
                    "available" => "available",
                    "backing-up" | "maintenance" | "modifying" | "upgrading" => "maintenance or backup",
                    "stopped" | "stopping" => "stopped or stopping",
                    "failed" | "storage-full" | "inaccessible-encryption-credentials" => "impaired",
                    "starting" | "creating" | "rebooting" => "starting or restarting",
                    _ => return None,
                };
                Some(Signal::new(status == "available", format!("Instance state · {status}")))
            },
        },
        Rule {
            code: codes[1],
            title: "Private and encrypted storage",
            action: "Verify public accessibility and encryption at rest. Plan private connectivity and an encrypted migration before changing access.",
            evaluate: |v| {
                let public = v.get("publicly_accessible")?.as_bool()?;
                let encrypted = v.get("storage_encrypted")?.as_bool()?;
                Some(Signal::new(!public && encrypted, format!("Publicly accessible {public} · storage encrypted {encrypted}")))
            },
        },
        Rule {
            code: codes[2],
            title: "Multi-AZ with automated backups",
            action: "Check Multi-AZ and backup retention against recovery objectives. Verify restore and failover in isolation.",
            evaluate: |v| {
                let multi = v.get("multi_az")?.as_bool()?;
                let days = v.get("backup_retention_period")?.as_u64()?;
                if days > 35 {
                    return None;
                }
                Some(Signal::new(multi && days > 0, format!("Multi-AZ {multi} · backup retention {days} days")))
            },
        },
        Rule {
            code: codes[3],
            title: "Sustained CPU capacity",
            action: performance,
            evaluate: |v| steady(v, "/instance_class", "db."),
        },
        Rule {
            code: codes[4],
            title: "General purpose volume generation",
            action: STORAGE,
            evaluate: |v| storage(v, "/storage_type"),
        },
        Rule {
            code: codes[5],
            title: "Graviton adoption",
            action: EFFICIENCY,
            evaluate: |v| efficiency(v, "/instance_class", "db."),
        },
    ]
}

pub(super) const MYSQL: [Rule; 6] = rds(
    ["MYSQL_OPS", "MYSQL_PRIVATE", "MYSQL_RECOVERY", "MYSQL_CPU", "MYSQL_STORAGE", "MYSQL_ARM"],
    "Check the instance class. For burstable nodes correlate CPU credits with Performance Schema digest latency before resizing.",
);
pub(super) const POSTGRES: [Rule; 6] = rds(
    ["POSTGRES_OPS", "POSTGRES_PRIVATE", "POSTGRES_RECOVERY", "POSTGRES_CPU", "POSTGRES_STORAGE", "POSTGRES_ARM"],
    "Check the instance class. For burstable nodes compare CPU credits with pg_stat_statements execution times and wait events.",
);

pub(super) const REDIS: [Rule; 6] = [
    Rule {
        code: "REDIS_PATCH",
        title: "Automatic minor upgrades",
        action: "Confirm upgrade settings and maintenance windows. Test client compatibility and document patch ownership if automatic upgrades are disabled.",
        evaluate: |v| {
            let enabled = v.get("auto_minor_version_upgrade")?.as_bool()?;
            Some(Signal::new(enabled, format!("Automatic minor upgrades {enabled}")))
        },
    },
    Rule {
        code: "REDIS_ENCRYPTION",
        title: "Cache encryption",
        action: "Collect encryption settings. Verify TLS clients and encrypted backup compatibility before changing configuration.",
        evaluate: |v| encrypted(v.get("at_rest_encryption_enabled")?, v.get("transit_encryption_enabled")?),
    },
    Rule {
        code: "REDIS_SNAPSHOT",
        title: "Snapshot retention enabled",
        action: "Check snapshot retention and restore tests. For disposable caches verify that the source can safely repopulate the cache.",
        evaluate: |v| {
            let days = v.get("snapshot_retention_limit")?.as_u64()?;
            if days > 35 {
                return None;
            }
            Some(Signal::new(days > 0, format!("Snapshot retention {days} days")))
        },
    },
    Rule {
        code: "REDIS_CPU",
        title: "Sustained cache CPU capacity",
        action: "Check node type. For burstable caches compare CPU credits with engine CPU and command latency under peak load.",
        evaluate: |v| steady(v, "/cache_node_type", "cache."),
    },
    Rule {
        code: "REDIS_RETENTION_COST",
        title: "Snapshot retention within a week",
        action: "Check snapshot retention. Beyond this seven-day review threshold, compare stored bytes with recovery requirements before shortening retention.",
        evaluate: |v| {
            let days = v.get("snapshot_retention_limit")?.as_u64()?;
            if !(1..=35).contains(&days) {
                return None;
            }
            Some(Signal::new(days <= 7, format!("Snapshot retention {days} days")))
        },
    },
    Rule {
        code: "REDIS_ARM",
        title: "Graviton adoption",
        action: EFFICIENCY,
        evaluate: |v| efficiency(v, "/cache_node_type", "cache."),
    },
];

pub(super) const OPENSEARCH: [Rule; 6] = [
    Rule {
        code: "OPENSEARCH_MANAGERS",
        title: "Dedicated cluster managers",
        action: "Check manager isolation and cluster-state update latency. Evaluate dedicated nodes for production traffic.",
        evaluate: |v| {
            let enabled = v.pointer("/cluster_config/dedicated_master_enabled")?.as_bool()?;
            Some(Signal::new(enabled, format!("Dedicated managers {enabled}")))
        },
    },
    Rule {
        code: "OPENSEARCH_ENCRYPTION",
        title: "Storage and node-to-node encryption",
        action: "Check storage and node-to-node encryption separately. Plan compatibility checks before enabling them.",
        evaluate: |v| encrypted(v.pointer("/encryption_at_rest_options/enabled")?, v.pointer("/node_to_node_encryption_options/enabled")?),
    },
    Rule {
        code: "OPENSEARCH_AZ",
        title: "Zone-aware data nodes",
        action: "Check zone awareness and data node count. Verify replica placement and capacity under a zone outage.",
        evaluate: |v| {
            let enabled = v.pointer("/cluster_config/zone_awareness_enabled")?.as_bool()?;
            let nodes = v.pointer("/cluster_config/instance_count")?.as_u64()?;
            if nodes == 0 {
                return None;
            }
            Some(Signal::new(enabled && nodes >= 2, format!("Zone awareness {enabled} · {nodes} data nodes")))
        },
    },
    Rule {
        code: "OPENSEARCH_CPU",
        title: "Sustained search CPU capacity",
        action: "Check data node types. Compare CPU credits, JVM pressure and search rejections before changing burstable nodes.",
        evaluate: |v| steady(v, "/cluster_config/instance_type", ""),
    },
    Rule {
        code: "OPENSEARCH_STORAGE",
        title: "General purpose EBS generation",
        action: STORAGE,
        evaluate: |v| {
            if !v.pointer("/ebs_options/ebs_enabled")?.as_bool()? {
                return None;
            }
            storage(v, "/ebs_options/volume_type")
        },
    },
    Rule {
        code: "OPENSEARCH_ARM",
        title: "Graviton adoption",
        action: EFFICIENCY,
        evaluate: |v| efficiency(v, "/cluster_config/instance_type", ""),
    },
];

fn lifecycle(v: &Value, multipart: bool) -> Option<Signal> {
    let rules = v.get("lifecycle_rules")?.as_array()?;
    let mut effective = 0;
    for rule in rules {
        match rule.get("status")?.as_str()? {
            "Enabled" => {}
            "Disabled" => continue,
            _ => return None,
        }
        let active = if multipart {
            match rule.get("abort_multipart_days") {
                Some(days) => days.as_u64()? > 0,
                None => false,
            }
        } else {
            let transition = matches!(
                rule.get("storage_class").and_then(Value::as_str),
                Some(
                    "STANDARD_IA"
                        | "ONEZONE_IA"
                        | "INTELLIGENT_TIERING"
                        | "GLACIER_IR"
                        | "GLACIER"
                        | "DEEP_ARCHIVE"
                )
            );
            let expiration = match rule.get("expiration_days") {
                Some(days) => days.as_u64()? > 0,
                None => false,
            };
            transition || expiration
        };
        if active {
            effective += 1;
        }
    }
    Some(Signal::new(
        effective > 0,
        format!(
            "{effective} matching enabled rules out of {} recorded rules",
            rules.len()
        ),
    ))
}

pub(super) const S3: [Rule; 6] = [
    Rule {
        code: "S3_REGION",
        title: "Bucket location identified",
        action: "Collect the bucket location. Confirm regional ownership and incident routing in the runbook.",
        evaluate: |v| {
            let region = v.get("region")?.as_str()?;
            let prefix = region.split('-').next()?;
            if !region.ends_with(|ch: char| ch.is_ascii_digit()) || prefix.len() != 2 || !region.contains('-') || !region.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
                return None;
            }
            Some(Signal::new(true, "Bucket region recorded".to_string()))
        },
    },
    Rule {
        code: "S3_PUBLIC_BLOCK",
        title: "All bucket public access blocks enabled",
        action: "Inspect all four bucket controls and account-level overrides. A disabled bucket control alone does not prove public access.",
        evaluate: |v| {
            let block = v.get("public_access_block")?;
            let mut count = 0;
            for key in ["block_public_acls", "ignore_public_acls", "block_public_policy", "restrict_public_buckets"] {
                if block.get(key)?.as_bool()? {
                    count += 1;
                }
            }
            Some(Signal::new(count == 4, format!("{count} of 4 bucket public access controls enabled")))
        },
    },
    Rule {
        code: "S3_VERSIONING",
        title: "Object versioning enabled",
        action: "Check versioning and restore a test object. Review noncurrent version retention and deletion protection.",
        evaluate: |v| {
            let enabled = v.get("versioning_enabled")?.as_bool()?;
            Some(Signal::new(enabled, format!("Object versioning {enabled}")))
        },
    },
    Rule {
        code: "S3_LATENCY",
        title: "First-byte p95 within target",
        action: "Collect FirstByteLatency p95 and the workload target in milliseconds. Investigate request mix and slow prefixes if above target.",
        evaluate: |v| {
            let ms = v.get("first_byte_latency_p95_ms")?.as_f64()?;
            let target = v.get("first_byte_latency_target_ms")?.as_f64()?;
            if ms < 0.0 || target <= 0.0 {
                return None;
            }
            Some(Signal::new(ms <= target, format!("First byte p95 {ms} ms · target {target} ms")))
        },
    },
    Rule {
        code: "S3_LIFECYCLE",
        title: "Lifecycle transition or day-based expiration",
        action: "Collect lifecycle rules. Check enabled transition or expiration scope against access patterns, retrieval charges and retention obligations.",
        evaluate: |v| lifecycle(v, false),
    },
    Rule {
        code: "S3_MULTIPART",
        title: "Incomplete multipart upload cleanup",
        action: "Collect lifecycle rules. Check prefix coverage and select a cleanup interval longer than legitimate uploads.",
        evaluate: |v| lifecycle(v, true),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_inventory_and_malformed_flags_are_not_a_pass() {
        for rules in [&MYSQL, &POSTGRES, &REDIS, &OPENSEARCH, &S3] {
            for rule in rules {
                assert!((rule.evaluate)(&json!({})).is_none(), "{}", rule.code);
            }
        }
        assert!((MYSQL[1].evaluate)(
            &json!({"storage_encrypted":"true","publicly_accessible":false})
        )
        .is_none());
        assert!((REDIS[1].evaluate)(&json!({"at_rest_encryption_enabled":true})).is_none());
        assert!((S3[0].evaluate)(&json!({"region":"FIX_ME"})).is_none());
        assert!(
            (OPENSEARCH[2].evaluate)(&json!({"cluster_config":{"instance_count":2}})).is_none()
        );
    }

    #[test]
    fn actual_sync_shapes_produce_distinct_security_and_resilience_evidence() {
        let rds = json!({"status":"available","instance_class":"db.r6g.large","multi_az":true,
            "storage_type":"gp3","backup_retention_period":3,"publicly_accessible":false,
            "storage_encrypted":true});
        for rules in [&MYSQL, &POSTGRES] {
            for rule in rules {
                assert!((rule.evaluate)(&rds).unwrap().good, "{}", rule.code);
            }
            assert!(
                !(rules[1].evaluate)(&json!({"publicly_accessible":true,"storage_encrypted":true}))
                    .unwrap()
                    .good
            );
            assert!(
                !(rules[2].evaluate)(&json!({"multi_az":true,"backup_retention_period":0}))
                    .unwrap()
                    .good
            );
        }
        assert!(
            !(REDIS[1].evaluate)(
                &json!({"at_rest_encryption_enabled":true,"transit_encryption_enabled":false})
            )
            .unwrap()
            .good
        );
        assert!(
            (OPENSEARCH[1].evaluate)(&json!({"encryption_at_rest_options":{"enabled":true},
            "node_to_node_encryption_options":{"enabled":true}}))
            .unwrap()
            .good
        );
        assert!(
            !(OPENSEARCH[2].evaluate)(
                &json!({"cluster_config":{"zone_awareness_enabled":true,"instance_count":1}})
            )
            .unwrap()
            .good
        );
    }

    #[test]
    fn s3_missing_evidence_differs_from_empty_and_disabled_rules() {
        let enabled = json!({"lifecycle_rules":[{"status":"Enabled","expiration_days":90,"abort_multipart_days":7}]});
        for rule in [&S3[4], &S3[5]] {
            assert!((rule.evaluate)(&enabled).unwrap().good);
            assert!(
                !(rule.evaluate)(&json!({"lifecycle_rules":[]}))
                    .unwrap()
                    .good
            );
            assert!(!(rule.evaluate)(&json!({"lifecycle_rules":[{"status":"Disabled","expiration_days":1,"abort_multipart_days":1}]})).unwrap().good);
            assert!((rule.evaluate)(&json!({"lifecycle_rules":[{"status":"invalid"}]})).is_none());
        }
        assert!((S3[3].evaluate)(&json!({"first_byte_latency_p95_ms":25})).is_none());
        assert!(
            !(S3[3].evaluate)(
                &json!({"first_byte_latency_p95_ms":25,"first_byte_latency_target_ms":20})
            )
            .unwrap()
            .good
        );
    }
}
