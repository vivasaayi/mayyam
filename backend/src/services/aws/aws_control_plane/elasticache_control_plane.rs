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
use crate::models::aws_auth::AccountAuthInfo;
use crate::models::aws_resource::{AwsResourceDto, Model as AwsResourceModel};
use crate::services::aws::client_factory::AwsClientFactory;
use crate::services::AwsService;
use aws_sdk_elasticache::Client as ElasticacheClient;
use serde_json::json;
use std::sync::Arc;
use tracing::{debug, error};
use uuid::Uuid;

pub struct ElasticacheControlPlane {
    aws_service: Arc<AwsService>,
}

impl ElasticacheControlPlane {
    pub fn new(aws_service: Arc<AwsService>) -> Self {
        Self { aws_service }
    }

    pub async fn sync_clusters(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing ElastiCache clusters for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let client = self
            .aws_service
            .create_elasticache_client(aws_account_dto)
            .await?;

        // Get ElastiCache clusters from AWS
        let response = client
            .describe_cache_clusters()
            .show_cache_node_info(true)
            .send()
            .await
            .map_err(|e| {
                error!("Failed to describe ElastiCache clusters: {}", e);
                let inner_aws_error = e.into_service_error();
                error!("Error raw response: {:?}", inner_aws_error);
                AppError::ExternalService(format!(
                    "Failed to describe ElastiCache clusters: {}",
                    inner_aws_error
                ))
            })?;

        let mut clusters = Vec::new();

        debug!(
            "Fetched {} ElastiCache clusters",
            response.cache_clusters().len()
        );

        for cache_cluster in response.cache_clusters() {
            let cluster_id = cache_cluster.cache_cluster_id().unwrap_or("");
            debug!("Found ElastiCache cluster: {}", &cluster_id);

            // Get ARN for the cluster
            let arn = cache_cluster.arn().unwrap_or("");

            // Get tags for the cluster
            let tags_response = client
                .list_tags_for_resource()
                .resource_name(arn)
                .send()
                .await
                .map_err(|e| {
                    AppError::ExternalService(format!(
                        "Failed to get tags for ElastiCache cluster {}: {}",
                        cluster_id, e
                    ))
                })?;

            let mut tags_map = serde_json::Map::new();
            let mut name = None;

            for tag in tags_response.tag_list() {
                // FIX ME
                // if let (Some(key), Some(value)) = (tag.key(), tag.value()) {
                //     if key == "Name" {
                //         name = Some(value.to_string());
                //     }
                //     tags_map.insert(key.to_string(), json!(value));
                // }
            }

            // If no name tag was found, use the cluster ID as name
            if name.is_none() {
                name = Some(cluster_id.to_string());
            }

            // Build resource data

            let mut resource_data = serde_json::Map::new();
            if let [node] = cache_cluster.cache_nodes() {
                if let Some(id) = node.cache_node_id() {
                    resource_data.insert("cache_node_id".into(), json!(id));
                }
            }

            if let Some(engine) = cache_cluster.engine() {
                resource_data.insert("engine".to_string(), json!(engine));
            }

            if let Some(version) = cache_cluster.engine_version() {
                resource_data.insert("engine_version".to_string(), json!(version));
            }

            if let Some(node_type) = cache_cluster.cache_node_type() {
                resource_data.insert("cache_node_type".to_string(), json!(node_type));
            }

            if let Some(node_count) = cache_cluster.num_cache_nodes() {
                resource_data.insert("num_cache_nodes".to_string(), json!(node_count));
            }

            // Handle port from configuration endpoint or first node
            let mut port_added = false;
            if let Some(config_endpoint) = cache_cluster.configuration_endpoint() {
                resource_data.insert("port".to_string(), json!(config_endpoint.port()));
                port_added = true;
            }

            if !port_added {
                // FIX ME
                // if let Some(nodes) = cache_cluster.cache_nodes() {
                //     if let Some(first_node) = nodes.first() {
                //         if let Some(endpoint) = first_node.endpoint() {
                //             resource_data.insert("port".to_string(), json!(endpoint.port()));
                //         }
                //     }
                // }
            }

            if let Some(status) = cache_cluster.cache_cluster_status() {
                resource_data.insert("status".to_string(), json!(status));
            }

            if let Some(window) = cache_cluster.preferred_maintenance_window() {
                resource_data.insert("preferred_maintenance_window".to_string(), json!(window));
            }

            if let Some(retention) = cache_cluster.snapshot_retention_limit() {
                resource_data.insert("snapshot_retention_limit".to_string(), json!(retention));
            }

            if let Some(window) = cache_cluster.snapshot_window() {
                resource_data.insert("snapshot_window".to_string(), json!(window));
            }

            if let Some(encryption) = cache_cluster.at_rest_encryption_enabled() {
                resource_data.insert("at_rest_encryption_enabled".to_string(), json!(encryption));
            }

            if let Some(encryption) = cache_cluster.transit_encryption_enabled() {
                resource_data.insert("transit_encryption_enabled".to_string(), json!(encryption));
            }

            if let Some(auth) = cache_cluster.auth_token_enabled() {
                resource_data.insert("auth_token_enabled".to_string(), json!(auth));
            }

            resource_data.insert(
                "auto_minor_version_upgrade".to_string(),
                json!(cache_cluster.auto_minor_version_upgrade()),
            );

            // Create resource DTO
            let cluster = AwsResourceDto {
                id: None,
                account_id: aws_account_dto.account_id.clone(),
                profile: aws_account_dto.profile.clone(),
                region: aws_account_dto.default_region.clone().to_string(),
                resource_type: "ElasticacheCluster".to_string(),
                resource_id: cluster_id.to_string(),
                arn: arn.to_string(),
                name,
                tags: serde_json::Value::Object(tags_map),
                resource_data: serde_json::Value::Object(resource_data),
                sync_id: Some(sync_id),
            };

            clusters.push(cluster);
        }

        Ok(clusters.into_iter().map(|c| c.into()).collect())
    }
}
