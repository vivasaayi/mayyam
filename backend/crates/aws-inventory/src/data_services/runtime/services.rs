use super::*;
fn sum(name: Text, n: f64) -> Probe {
    probe(name, "Sum", "events", Above(n))
}
fn peak(name: Text, unit: Text, n: f64) -> Probe {
    probe(name, "Maximum", unit, Above(n))
}
fn quiet(name: Text, stat: Text, unit: Text, n: f64) -> Probe {
    probe(name, stat, unit, Quiet(n))
}
pub(super) fn checks(service: &str) -> Vec<Check> {
    match service {
        "redis" => redis(),
        "opensearch" => opensearch(),
        "kafka" => kafka(),
        "kinesis" => kinesis(),
        "sqs" => sqs(),
        "dynamodb" => dynamodb(),
        "s3" => s3(),
        _ => vec![],
    }
}

fn redis() -> Vec<Check> {
    vec![

        check(
            "Connection churn",
            "Compare new connections to steady clients and inspect reconnects during deployments. Verify pool reuse.",
            vec![sum("NewConnections",1000.)],
        ),

        check(
            "Failed Redis authentication",
            "Correlate failed logins with credential rotations and client ACLs. Check authorized sources without inspecting payloads.",
            vec![sum("AuthenticationFailures",0.)],
        ),

        check(
            "Eviction pressure",
            "Check maxmemory policy and working set growth. Verify the backing store can absorb cache misses.",
            vec![sum("Evictions",0.),peak("DatabaseMemoryUsagePercentage","%",90.)],
        ),

        check(
            "Engine saturation",
            "Compare engine load with slow commands, large keys and hot shards. Avoid full key scans.",
            vec![peak("EngineCPUUtilization","%",80.)],
        ),

        check(
            "Low memory occupancy",
            "Confirm peak working set and failover capacity across a full cycle before reducing node size.",
            vec![quiet("DatabaseMemoryUsagePercentage","Maximum","%",20.)],
        ),

        check(
            "Allocator overhead",
            "Compare resident and logical bytes, dataset churn and expiration distribution. Check whether fragmentation is material in bytes.",
            vec![peak("MemoryFragmentationRatio","ratio",1.5)],
        ),
 ]
}

fn opensearch() -> Vec<Check> {
    vec![

        check(
            "Unassigned shards",
            "Use allocation explain for one shard. Check disk watermarks and recent node replacements.",
            vec![peak("Shards.unassigned","shards",0.)],
        ),

        check(
            "TLS negotiation errors",
            "Compare client protocol and cipher settings with the domain policy. Check certificate rotation and failed connections.",
            vec![sum("TLSNegotiationError",0.)],
        ),

        check(
            "Primary shard availability",
            "Inspect cluster health by index and restore points. Check allocation constraints before any recovery.",
            vec![peak("ClusterStatus.red","indicator",0.),peak("ClusterIndexWritesBlocked","indicator",0.)],
        ),

        check(
            "JVM and CPU pressure",
            "Compare old generation GC, query fanout and thread pool rejections. Inspect expensive aggregations and shard skew.",
            vec![peak("JVMMemoryPressure","%",80.),peak("CPUUtilization","%",80.)],
        ),

        check(
            "Idle compute",
            "Compare ingestion peaks, JVM usage and replica requirements before consolidating nodes.",
            vec![quiet("CPUUtilization","Maximum","%",15.)],
        ),

        check(
            "Deleted document footprint",
            "Compare deleted with live documents and segment bytes. Inspect rollover and retention policies before considering compaction.",
            vec![peak("DeletedDocuments","documents",1000000.)],
        ),
 ]
}

fn kafka() -> Vec<Check> {
    vec![

        check(
            "Controller presence",
            "Inspect elections, maintenance and quorum health if no controller was reported.",
            vec![probe("ActiveControllerCount","Minimum","controllers",Below(1.))],
        ),

        check(
            "Inter-broker transport",
            "Verify intra-cluster encryption and client TLS independently. Plan a rolling migration where required.",
            vec![flag("encryption_in_transit_in_cluster",true)],
        ),

        check(
            "Offline partitions",
            "Identify partitions without leaders. Check broker availability, ISR membership and replication before recovery.",
            vec![peak("OfflinePartitionsCount","partitions",0.)],
        ),

        check(
            "Partition footprint",
            "Compare partition count with broker count, leader skew and consumer concurrency. This cluster total excludes replicas.",
            vec![peak("GlobalPartitionCount","partitions",3000.)],
        ),

        check(
            "Topic proliferation",
            "Group topics by owner and retention policy. Verify recent producers and consumers before planning cleanup.",
            vec![peak("GlobalTopicCount","topics",500.)],
        ),

        check(
            "Empty cluster",
            "Confirm the cluster is not a standby or awaiting migration before evaluating consolidation.",
            vec![quiet("GlobalTopicCount","Maximum","topics",1.)],
        ),
 ]
}

fn kinesis() -> Vec<Check> {
    vec![

        check(
            "Batch delivery failures",
            "Inspect partial PutRecords failures, producer retries and partition key skew.",
            vec![sum("PutRecords.FailedRecords",0.)],
        ),

        check(
            "Stream encryption key reference",
            "Check the key identifier, key policy and producer and consumer grants in KMS.",
            vec![flag("has_encryption_key",true)],
        ),

        check(
            "Consumer lag",
            "Compare iterator age with retention and checkpoint progress. Check the slowest consumer and retry backlog.",
            vec![peak("GetRecords.IteratorAgeMilliseconds","ms",60000.)],
        ),

        check(
            "Read and write throttling",
            "Compare per-shard throughput and hot partition keys before resharding or changing capacity mode.",
            vec![sum("ReadProvisionedThroughputExceeded",0.),sum("WriteProvisionedThroughputExceeded",0.)],
        ),

        check(
            "Idle intake",
            "Verify producer health and business cycles. Compare on-demand and provisioned costs using actual shard hours.",
            vec![quiet("IncomingRecords","Sum","records",1.)],
        ),

        check(
            "Ingest volume",
            "Compare bytes per event against baseline. Check duplicates, batching and compression before increasing capacity.",
            vec![probe("IncomingBytes","Sum","bytes",Above(1073741824.))],
        ),
 ]
}

fn sqs() -> Vec<Check> {
    vec![

        check(
            "Visible backlog",
            "Compare send, receive and delete rates. Inspect worker saturation and retry behavior.",
            vec![peak("ApproximateNumberOfMessagesVisible","messages",1000.)],
        ),

        check(
            "Queue policy attachment",
            "Inspect attached resource policy principals, actions and source conditions. Attachment alone does not establish exposure.",
            vec![flag("has_queue_policy",false)],
        ),

        check(
            "Oldest pending message",
            "Compare age to the delivery objective and retention. Check dead letters and poison messages.",
            vec![peak("ApproximateAgeOfOldestMessage","s",300.)],
        ),

        check(
            "In-flight load",
            "Check processing duration against visibility timeout. Inspect concurrency limits and failed deletes.",
            vec![peak("ApproximateNumberOfMessagesNotVisible","messages",10000.)],
        ),

        check(
            "Empty polling overhead",
            "Compare empty receives with successful receives. Inspect client wait time and long polling settings.",
            vec![sum("NumberOfEmptyReceives",1000.)],
        ),

        check(
            "Large message transfer",
            "Review payload size distribution and repeated delivery. Consider compact encoding for oversized events.",
            vec![probe("SentMessageSize","Average","bytes",Above(131072.))],
        ),
 ]
}

fn dynamodb() -> Vec<Check> {
    vec![

        check(
            "Conditional write conflicts",
            "Check optimistic lock contention and expected idempotency failures before changing retry policy.",
            vec![sum("ConditionalCheckFailedRequests",100.)],
        ),

        check(
            "KMS key reference",
            "Compare key ownership with data policy. An AWS-owned key can be valid. Review key access and rotation requirements.",
            vec![flag("has_kms_reference",true)],
        ),

        check(
            "Write throttling",
            "Compare base table and index capacity, retry storms and hot keys. Verify exponential backoff.",
            vec![sum("WriteThrottleEvents",0.)],
        ),

        check(
            "Read throttling",
            "Review key distribution and scans. Separate table and secondary index read pressure.",
            vec![sum("ReadThrottleEvents",0.)],
        ),

        check(
            "Read capacity demand",
            "Review projected attributes, consistency level and scan frequency. Compare consumption with the billing mode.",
            vec![probe("ConsumedReadCapacityUnits","Sum","units",Above(300000.))],
        ),

        check(
            "Write amplification screen",
            "Compare capacity units per logical write with item size, index fanout and redundant updates.",
            vec![probe("ConsumedWriteCapacityUnits","Sum","units",Above(300000.))],
        ),
 ]
}

fn s3() -> Vec<Check> {
    vec![

        check(
            "Request traffic",
            "Correlate surges with client deployments and prefix access patterns. Confirm the monitored filter scope.",
            vec![sum("AllRequests",100000.)],
        ),

        check(
            "Client errors",
            "Separate authorization errors from missing keys using access logs. Check recent policy and signer changes.",
            vec![sum("4xxErrors",0.)],
        ),

        check(
            "Server errors",
            "Check regional impact, prefix distribution and retry backoff. Compare errors with total requests.",
            vec![sum("5xxErrors",0.)],
        ),

        check(
            "First byte latency",
            "Compare p95 with the workload objective. Split by operation and prefix and check network distance.",
            vec![probe("FirstByteLatency","p95","ms",Above(500.))],
        ),

        check(
            "Listing overhead",
            "Inspect repeated full listings. Consider a manifest or S3 Inventory for recurring discovery.",
            vec![sum("ListRequests",1000.)],
        ),

        check(
            "Download volume",
            "Review repeated object transfers, caching and compression. Compare bytes per successful request.",
            vec![probe("BytesDownloaded","Sum","bytes",Above(1073741824.))],
        ),
 ]
}
