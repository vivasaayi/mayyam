// Copyright (c) 2025 Rajan Panneer Selvam
//
// Licensed under the Business Source License 1.1 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.mariadb.com/bsl11
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Optional, read-only inventory enrichment. CloudWatch GetMetricData can incur
//! charges, so only an operator setting on the server can enable it.
use super::{client_factory::AwsClientFactory, AwsService};
use crate::models::{aws_account::AwsAccountDto, aws_resource::Model};
use aws_sdk_cloudwatch::{
    primitives::DateTime,
    types::{Dimension, Metric, MetricDataQuery, MetricStat, StatusCode},
    Client,
};
use mayyam_aws_inventory::data_services::runtime::metrics;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use tokio::time::{timeout, Duration};

const MAX_CALLS: usize = 9;
const MAX_ROWS_PER_TYPE: usize = 16;
const MAX_SERIES_PER_CALL: usize = 128;
type Samples = HashMap<usize, Map<String, Value>>;

pub(super) struct Collector {
    remaining: usize,
    client: Option<Client>,
    end: i64,
}

impl Collector {
    pub(super) fn new() -> Self {
        let enabled = std::env::var("MAYYAM_AWS_DATA_METRICS").as_deref() == Ok("true");
        Self {
            remaining: if enabled { MAX_CALLS } else { 0 },
            client: None,
            end: chrono::Utc::now().timestamp() / PERIOD * PERIOD,
        }
    }

    // One batch per resource type. Retain the response-to-row mapping locally
    // and never rely on the order of the returned series or their labels.
    pub(super) async fn collect(
        &mut self,
        service: &AwsService,
        account: &AwsAccountDto,
        rows: &[Model],
    ) -> Samples {
        let mut samples = Samples::new();
        if self.remaining == 0 {
            return samples;
        }
        let mut queries = Vec::new();
        let mut targets = HashMap::new();
        let mut count = 0;
        for (index, row) in rows.iter().enumerate() {
            if row.account_id != account.account_id || row.region != account.default_region {
                continue;
            }
            let specs = metrics(row);
            if specs.is_empty() {
                continue;
            }
            if count == MAX_ROWS_PER_TYPE || queries.len() + specs.len() > MAX_SERIES_PER_CALL {
                tracing::warn!("CloudWatch sample limit reached for this resource type");
                break;
            }
            count += 1;
            for spec in specs {
                let id = format!("m{}", queries.len());
                let dimensions = spec
                    .dimensions
                    .into_iter()
                    .map(|(name, value)| Dimension::builder().name(name).value(value).build())
                    .collect();
                let metric = Metric::builder()
                    .namespace(spec.namespace)
                    .metric_name(spec.name)
                    .set_dimensions(Some(dimensions))
                    .build();
                let stat = MetricStat::builder()
                    .metric(metric)
                    .period(PERIOD as i32)
                    .stat(spec.stat)
                    .build();
                queries.push(
                    MetricDataQuery::builder()
                        .id(&id)
                        .metric_stat(stat)
                        .return_data(true)
                        .build(),
                );
                targets.insert(id, (index, spec.name));
            }
        }
        if queries.is_empty() {
            return samples;
        }
        self.remaining -= 1;
        let fetch = async {
            if self.client.is_none() {
                self.client = Some(service.create_cloudwatch_client(account).await.ok()?);
            }
            self.client
                .as_ref()?
                .get_metric_data()
                .set_metric_data_queries(Some(queries))
                .start_time(DateTime::from_secs(self.end - WINDOW))
                .end_time(DateTime::from_secs(self.end))
                .send()
                .await
                .ok()
        };
        let Ok(Some(page)) = timeout(Duration::from_secs(6), fetch).await else {
            tracing::warn!("CloudWatch samples unavailable; continuing inventory without further metric requests");
            self.remaining = 0;
            return samples;
        };
        if page.next_token().is_some() {
            tracing::warn!("Skipping truncated CloudWatch sample batch");
            return samples;
        }
        for result in page.metric_data_results() {
            if result.status_code() != Some(&StatusCode::Complete) {
                continue;
            }
            let Some((index, name)) = result.id().and_then(|id| targets.remove(id)) else {
                continue;
            };
            let times: Vec<_> = result.timestamps().iter().map(|t| t.secs()).collect();
            if let Some(points) = sample_pairs(&times, result.values(), self.end) {
                samples
                    .entry(index)
                    .or_default()
                    .insert(name.to_owned(), json!(points));
            }
        }
        samples
    }
}

const PERIOD: i64 = 300;
const WINDOW: i64 = 2 * 3600;

fn sample_pairs(times: &[i64], values: &[f64], end: i64) -> Option<Vec<(i64, f64)>> {
    if times.len() != values.len() || times.is_empty() || times.len() > (WINDOW / PERIOD) as usize {
        return None;
    }
    let mut pairs: Vec<_> = times.iter().copied().zip(values.iter().copied()).collect();
    if pairs
        .iter()
        .any(|(t, v)| !(end - WINDOW..end).contains(t) || t % PERIOD != 0 || !v.is_finite())
    {
        return None;
    }
    pairs.sort_unstable_by_key(|(t, _)| *t);
    if pairs.windows(2).any(|p| p[0].0 == p[1].0) {
        return None;
    }
    Some(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_pairs_without_imputing_missing_buckets() {
        assert_eq!(
            sample_pairs(&[900, 300], &[4., 0.], 1200),
            Some(vec![(300, 0.), (900, 4.)])
        );
    }

    #[test]
    fn refuses_inconsistent_points() {
        for (timestamps, values) in [
            (vec![], vec![]),
            (vec![300], vec![]),
            (vec![300, 300], vec![9., 4.]),
            (vec![600], vec![f64::INFINITY]),
            (vec![900], vec![f64::NAN]),
            (vec![905], vec![8.]),
            (vec![1200], vec![6.]),
            (vec![-6300], vec![6.]),
        ] {
            assert_eq!(sample_pairs(&timestamps, &values, 1200), None);
        }
    }
}
