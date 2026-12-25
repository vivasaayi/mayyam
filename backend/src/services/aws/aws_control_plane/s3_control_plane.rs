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

use aws_sdk_s3::error::ProvideErrorMetadata;
use aws_sdk_s3::Client as S3Client;
use std::sync::Arc;
use uuid::Uuid;

use crate::errors::AppError;
use crate::models::aws_account::AwsAccountDto;
use crate::models::aws_auth::AccountAuthInfo;
use crate::models::aws_resource::{AwsResourceDto, Model as AwsResourceModel};
use crate::services::aws::client_factory::AwsClientFactory;
use crate::services::AwsService;
use serde_json::json;
use tracing::{debug, error, info, trace};

// Control plane implementation for S3
pub struct S3ControlPlane {
    aws_service: Arc<AwsService>,
}

impl S3ControlPlane {
    pub fn new(aws_service: Arc<AwsService>) -> Self {
        Self { aws_service }
    }

    pub async fn sync_buckets(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing S3 buckets for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );

        let client = self.aws_service.create_s3_client(aws_account_dto).await?;

        // Get buckets from AWS
        let response = client.list_buckets().send().await.map_err(|e| {
            error!("Failed to describe S3 buckets: {}", &e);
            let inner_aws_error = e.into_service_error();
            error!("Error raw response: {:?}", &inner_aws_error);
            AppError::ExternalService(format!("Failed to list S3 buckets: {}", inner_aws_error))
        })?;

        let mut buckets = Vec::new();

        debug!("Fetched {} buckets from S3", response.buckets().len());
        for aws_bucket in response.buckets() {
            let bucket_name = aws_bucket.name().unwrap_or("");
            debug!("Found S3 bucket: {}", &bucket_name);

            // Get bucket location/region
            let location_resp = client
                .get_bucket_location()
                .bucket(bucket_name)
                .send()
                .await
                .map_err(|e| {
                    AppError::ExternalService(format!(
                        "Failed to get bucket location for {}: {}",
                        bucket_name, e
                    ))
                })?;

            let bucket_region = match location_resp.location_constraint().map(|c| c.as_str()) {
                None => "us-east-1",
                Some("EU") => "eu-west-1",
                Some(region) => region,
            };

            if bucket_region != aws_account_dto.default_region {
                continue;
            }

            // Get bucket tags if available
            let mut tags_map = serde_json::Map::new();

            match client.get_bucket_tagging().bucket(bucket_name).send().await {
                Ok(tagging_resp) => {
                    for tag in tagging_resp.tag_set() {
                        // FIX ME
                        // if let (Some(key), Some(value)) = (tag.key(), tag.value()) {
                        //     tags_map.insert(key.to_string(), json!(value));
                        // }
                    }
                }
                Err(_) => {
                    // Bucket might not have tags, that's okay
                }
            };

            // Check versioning status
            let versioning_resp = client
                .get_bucket_versioning()
                .bucket(bucket_name)
                .send()
                .await
                .map_err(|e| {
                    AppError::ExternalService(format!(
                        "Failed to get versioning for {}: {}",
                        bucket_name, e
                    ))
                })?;

            let versioning_enabled = versioning_resp
                .status()
                .map(|s| s.as_str() == "Enabled")
                .unwrap_or(false);

            // Check lifecycle rules if available
            let mut lifecycle_rules = Vec::new();

            let lifecycle_known = match client
                .get_bucket_lifecycle_configuration()
                .bucket(bucket_name)
                .send()
                .await
            {
                Ok(lifecycle_resp) => {
                    for rule in lifecycle_resp.rules() {
                        let mut rule_data = serde_json::Map::new();

                        if let Some(id) = rule.id() {
                            rule_data.insert("id".to_string(), json!(id));
                        }

                        if let Some(prefix) = rule.prefix() {
                            rule_data.insert("prefix".to_string(), json!(prefix));
                        }

                        rule_data.insert("status".to_string(), json!(rule.status().as_str()));

                        if let Some(days) = rule.expiration().and_then(|e| e.days()) {
                            rule_data.insert("expiration_days".into(), json!(days));
                        }
                        if let Some(days) = rule
                            .abort_incomplete_multipart_upload()
                            .and_then(|a| a.days_after_initiation())
                        {
                            rule_data.insert("abort_multipart_days".into(), json!(days));
                        }

                        for transition in rule.transitions() {
                            // Days is not an Option in the AWS SDK
                            rule_data
                                .insert("transition_days".to_string(), json!(transition.days()));

                            if let Some(storage_class) =
                                transition.storage_class().map(|s| s.as_str())
                            {
                                rule_data.insert("storage_class".to_string(), json!(storage_class));
                            }
                        }

                        lifecycle_rules.push(serde_json::Value::Object(rule_data));
                    }
                    true
                }
                Err(e) => e.code() == Some("NoSuchLifecycleConfiguration"),
            };

            // Collect default-encryption posture. A successful response with an
            // SSE rule means encryption is on; the
            // ServerSideEncryptionConfigurationNotFound service error is AWS
            // telling us there is no default encryption (a real security
            // finding), so we persist an explicit disabled marker. Any other
            // error (AccessDenied, throttling, network) leaves the key absent so
            // the evaluator reports the posture as uncollected rather than
            // guessing it is secure.
            let encryption_value = match client
                .get_bucket_encryption()
                .bucket(bucket_name)
                .send()
                .await
            {
                Ok(resp) => {
                    let default_rule = resp
                        .server_side_encryption_configuration()
                        .and_then(|c| c.rules().first())
                        .and_then(|r| r.apply_server_side_encryption_by_default());
                    match default_rule {
                        Some(def) => Some(json!({
                            "enabled": true,
                            "sse_algorithm": def.sse_algorithm().as_str(),
                            "kms_master_key_id": def.kms_master_key_id(),
                        })),
                        None => Some(json!({ "enabled": false })),
                    }
                }
                Err(e) => {
                    if e.code() == Some("ServerSideEncryptionConfigurationNotFoundError") {
                        Some(json!({ "enabled": false }))
                    } else {
                        debug!(
                            "Could not collect encryption for bucket {}: {}",
                            bucket_name, e
                        );
                        None
                    }
                }
            };

            // Collect public-access-block posture. A missing configuration
            // (NoSuchPublicAccessBlockConfiguration) means nothing is blocked at
            // the bucket level -> record all flags false and mark it
            // unconfigured. Unknown errors leave the key absent.
            let public_access_block_value = match client
                .get_public_access_block()
                .bucket(bucket_name)
                .send()
                .await
            {
                Ok(resp) => {
                    let cfg = resp.public_access_block_configuration();
                    Some(json!({
                        "block_public_acls": cfg.and_then(|c| c.block_public_acls()).unwrap_or(false),
                        "ignore_public_acls": cfg.and_then(|c| c.ignore_public_acls()).unwrap_or(false),
                        "block_public_policy": cfg.and_then(|c| c.block_public_policy()).unwrap_or(false),
                        "restrict_public_buckets": cfg.and_then(|c| c.restrict_public_buckets()).unwrap_or(false),
                        "configured": true,
                    }))
                }
                Err(e) => {
                    if e.code() == Some("NoSuchPublicAccessBlockConfiguration") {
                        Some(json!({
                            "block_public_acls": false,
                            "ignore_public_acls": false,
                            "block_public_policy": false,
                            "restrict_public_buckets": false,
                            "configured": false,
                        }))
                    } else {
                        debug!(
                            "Could not collect public access block for bucket {}: {}",
                            bucket_name, e
                        );
                        None
                    }
                }
            };

            // Build resource data
            let mut resource_data = serde_json::Map::new();

            if let Some(creation_date) = aws_bucket.creation_date() {
                // Properly handle the Result from fmt
                if let Ok(formatted_date) =
                    creation_date.fmt(aws_smithy_types::date_time::Format::DateTime)
                {
                    resource_data.insert("creation_date".to_string(), json!(formatted_date));
                }
            }

            if let Ok(filter) = std::env::var("MAYYAM_S3_METRICS_FILTER_ID") {
                if !filter.trim().is_empty() && filter.len() <= 64 {
                    resource_data.insert("request_filter_id".into(), json!(filter));
                }
            }
            resource_data.insert("region".to_string(), json!(bucket_region));
            resource_data.insert("versioning_enabled".to_string(), json!(versioning_enabled));

            if lifecycle_known {
                resource_data.insert("lifecycle_rules".to_string(), json!(lifecycle_rules));
            }

            if let Some(encryption) = encryption_value {
                resource_data.insert("encryption".to_string(), encryption);
            }

            if let Some(public_access_block) = public_access_block_value {
                resource_data.insert("public_access_block".to_string(), public_access_block);
            }

            // Create resource DTO
            let bucket = AwsResourceDto {
                id: None,
                account_id: aws_account_dto.account_id.clone(),
                profile: aws_account_dto.profile.clone(),
                region: aws_account_dto.default_region.clone(),
                resource_type: "S3Bucket".to_string(),
                resource_id: bucket_name.to_string(),
                arn: format!("arn:aws:s3:::{}", bucket_name),
                name: Some(bucket_name.to_string()),
                tags: serde_json::Value::Object(tags_map),
                resource_data: serde_json::Value::Object(resource_data),
                sync_id: Some(sync_id),
            };

            buckets.push(bucket);
        }

        Ok(buckets.into_iter().map(|b| b.into()).collect())
    }
}
