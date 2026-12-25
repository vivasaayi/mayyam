# AWS data diagnostics

Open **AWS data pillars** as an administrator. Choose an account and Region,
load remaining pages, then select Configuration or Runtime and a pillar.
A cell counts resource checks. A pass applies only to that screen.
Review the evidence, time and action for the resource before making a change.
The dashboard uses saved observations. Refreshing it never calls AWS.

## Collection

The AWS inventory sync process must have a scoped account in the intended
Region. Set `MAYYAM_AWS_DATA_METRICS=true` on that process only after approving
CloudWatch GetMetricData charges and granting the sync role
`cloudwatch:GetMetricData`. The default is off. No monitoring or remediation
resources are created. An inventory-only managed gateway cannot start syncs.
S3 also requires an existing request metrics configuration and its
`MAYYAM_S3_METRICS_FILTER_ID`. Use a consistent filter scope across buckets.
ElastiCache uses the node ID returned for a single-node cache cluster.
Kafka uses MSK cluster metrics. Broker and consumer group data are outside
this view. Missing dimensions and unpublished metrics leave gaps.

Each regional sync attempts at most nine batches, each with up to 16 resources
and 128 series, subject to SDK retries. Later resources may lack data.
A timeout or request failure ends enrichment for the regional sync. A truncated
response or incomplete series is skipped. Measurements are retained in AWS
inventory history. Scope access and retention accordingly. Disable the setting
and restart the collector to stop further calls.

## Interpretation

Each sync requests the last two hours in completed five-minute buckets.
A normal threshold screen uses three consecutive samples. Low activity
screens require twelve. A latest sample older than 15 minutes is stale.
Configuration older than 24 hours or dated in the future is stale.
The chart shows the latest saved window, not a continuous live feed.
Thresholds are initial prompts. Compare with workload objectives and full
business cycles. Resource activity alone cannot quantify savings or emissions.

Local anomaly detection compares the last three samples with 12–21 preceding
samples using three nearest neighbors. All three must shift consistently.
Concurrent changes warrant investigation but do not establish causality.
Rule findings are marked separately. No metrics go to an external model.
On MySQL and PostgreSQL the SQL panel offers reviewed, bounded result sets.
Use a read-only monitoring role, short timeouts and a suitable test environment.
No SQL is run through the dashboard.
