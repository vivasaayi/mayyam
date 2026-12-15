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

use crate::errors::AppError;
use crate::models::aws_account::AwsAccountDto;
use crate::services::aws::aws_data_plane::cloudwatch::{
    CloudWatchMetrics, CloudWatchMetricsRequest as DataPlaneCloudWatchMetricsRequest,
    CloudWatchService,
};
use crate::services::aws::aws_types::cloud_watch::{
    CloudWatchMetricsRequest, CloudWatchMetricsResult,
};
use crate::services::aws::client_factory::AwsClientFactory;
use crate::services::AwsService;
use serde_json::json;
use std::sync::Arc;

// Data plane implementation for EC2
pub struct Ec2DataPlane {
    aws_service: Arc<AwsService>,
}

impl Ec2DataPlane {
    pub fn new(aws_service: Arc<AwsService>) -> Self {
        Self { aws_service }
    }

    pub async fn get_instance_metrics(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &CloudWatchMetricsRequest,
    ) -> Result<CloudWatchMetricsResult, AppError> {
        let cloudwatch_service = CloudWatchService::new(self.aws_service.clone());
        let data_plane_request = DataPlaneCloudWatchMetricsRequest {
            resource_type: request.resource_type.clone(),
            resource_id: request.resource_id.clone(),
            region: request.region.clone(),
            metrics: request.metrics.clone(),
            start_time: request.start_time,
            end_time: request.end_time,
            period: request.period,
        };
        let result = cloudwatch_service
            .get_metrics(aws_account_dto, &data_plane_request)
            .await?;

        Ok(CloudWatchMetricsResult {
            resource_id: result.resource_id,
            resource_type: result.resource_type,
            metrics: result
                .metrics
                .into_iter()
                .map(
                    |metric| crate::services::aws::aws_types::cloud_watch::CloudWatchMetricData {
                        namespace: metric.namespace,
                        metric_name: metric.metric_name,
                        unit: metric.unit,
                        datapoints: metric
                            .datapoints
                            .into_iter()
                            .map(|datapoint| {
                                crate::services::aws::aws_types::cloud_watch::CloudWatchDatapoint {
                                    timestamp: datapoint.timestamp,
                                    value: datapoint.value,
                                    unit: datapoint.unit,
                                }
                            })
                            .collect(),
                    },
                )
                .collect(),
        })
    }

    pub async fn get_instance_status(
        &self,
        aws_account_dto: &AwsAccountDto,
        instance_id: &str,
    ) -> Result<serde_json::Value, AppError> {
        let client = self.aws_service.create_ec2_client(aws_account_dto).await?;

        let result = client
            .describe_instance_status()
            .instance_ids(instance_id)
            .include_all_instances(true)
            .send()
            .await
            .map_err(|_| AppError::CloudProvider("EC2 status request failed".into()))?;
        result
            .instance_statuses()
            .iter()
            .find(|row| row.instance_id() == Some(instance_id))
            .map(status_json)
            .ok_or_else(|| AppError::NotFound("No EC2 instance status available".into()))
    }

    pub async fn get_instance_console_output(
        &self,
        aws_account_dto: &AwsAccountDto,
        instance_id: &str,
    ) -> Result<String, AppError> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let client = self.aws_service.create_ec2_client(aws_account_dto).await?;
        let result = client
            .get_console_output()
            .instance_id(instance_id)
            .send()
            .await
            .map_err(|_| AppError::CloudProvider("EC2 console request failed".into()))?;
        let output = result
            .output()
            .ok_or_else(|| AppError::NotFound("No EC2 console output available".into()))?;
        let decoded = STANDARD
            .decode(output)
            .map_err(|_| AppError::CloudProvider("Invalid console encoding".into()))?;
        Ok(String::from_utf8_lossy(&decoded).into_owned())
    }

    pub async fn monitor_instances(
        &self,
        _aws_account_dto: &AwsAccountDto,
        _instance_ids: &[String],
    ) -> Result<Vec<(String, bool)>, AppError> {
        Err(AppError::NotImplemented(
            "EC2 monitoring changes are unavailable".into(),
        ))
    }

    pub async fn unmonitor_instances(
        &self,
        _aws_account_dto: &AwsAccountDto,
        _instance_ids: &[String],
    ) -> Result<Vec<(String, bool)>, AppError> {
        Err(AppError::NotImplemented(
            "EC2 monitoring changes are unavailable".into(),
        ))
    }
}

fn status_json(row: &aws_sdk_ec2::types::InstanceStatus) -> serde_json::Value {
    let checks = |summary: &aws_sdk_ec2::types::InstanceStatusSummary| {
        json!({
            "status":summary.status().map(|s|s.as_str()),
            "details":summary.details().iter().map(|detail| json!({
                "name":detail.name().map(|n|n.as_str()),
                "status":detail.status().map(|s|s.as_str())
            })).collect::<Vec<_>>()
        })
    };
    json!({
        "instance_id": row.instance_id(),
        "instance_state":row.instance_state().map(|state| json!({"code":state.code(),"name":state.name().map(|n|n.as_str())})),
        "system_status":row.system_status().map(checks),
        "instance_status":row.instance_status().map(checks)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_sdk_ec2::types::{
        InstanceState, InstanceStateName, InstanceStatus, InstanceStatusSummary, SummaryStatus,
    };

    #[test]
    fn reports_impaired_checks_and_missing_evidence_without_inventing_health() {
        let status = InstanceStatus::builder()
            .instance_id("i-test")
            .instance_state(
                InstanceState::builder()
                    .name(InstanceStateName::Stopped)
                    .code(80)
                    .build(),
            )
            .system_status(
                InstanceStatusSummary::builder()
                    .status(SummaryStatus::Impaired)
                    .build(),
            )
            .build();
        let result = status_json(&status);
        assert_eq!(result["instance_state"]["name"], "stopped");
        assert_eq!(result["system_status"]["status"], "impaired");
        assert!(result["instance_status"].is_null());
    }
}
