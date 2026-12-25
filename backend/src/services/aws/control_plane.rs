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
use crate::models::aws_resource::{AwsResourceDto, AwsResourceType, Model as AwsResourceModel};
use crate::models::cloud_resource::CloudResourceDto;
use crate::services::aws::AwsService;
use aws_sdk_kinesis::types::StreamDescription;
use chrono::Utc;
use serde_json::{json, Value};
use std::sync::Arc;
use tracing::{debug, error, info};
use uuid::Uuid;

// Import control planes from their respective modules
use crate::services::aws::aws_control_plane::amazonmq_control_plane::AmazonMqControlPlane;
use crate::services::aws::aws_control_plane::api_gateway_control_plane::ApiGatewayControlPlane;
use crate::services::aws::aws_control_plane::cloudfront_control_plane::CloudFrontControlPlane;
use crate::services::aws::aws_control_plane::dynamodb_control_plane::DynamoDbControlPlane;
use crate::services::aws::aws_control_plane::ebs_control_plane::EbsControlPlane;
use crate::services::aws::aws_control_plane::ec2_control_plane::Ec2ControlPlane;
use crate::services::aws::aws_control_plane::efs_control_plane::EfsControlPlane;
use crate::services::aws::aws_control_plane::elasticache_control_plane::ElasticacheControlPlane;
use crate::services::aws::aws_control_plane::iam_control_plane::IamControlPlane;
use crate::services::aws::aws_control_plane::kinesis_control_plane::KinesisControlPlane;
use crate::services::aws::aws_control_plane::lambda_control_plane::LambdaControlPlane;
use crate::services::aws::aws_control_plane::load_balancer_control_plane::LoadBalancerControlPlane;
use crate::services::aws::aws_control_plane::opensearch_control_plane::OpenSearchControlPlane;
use crate::services::aws::aws_control_plane::rds_control_plane::RdsControlPlane;
use crate::services::aws::aws_control_plane::s3_control_plane::S3ControlPlane;
use crate::services::aws::aws_control_plane::sns_control_plane::SnsControlPlane;
use crate::services::aws::aws_control_plane::sqs_control_plane::SqsControlPlane;
use crate::services::aws::aws_control_plane::vpc_control_plane::VpcControlPlane;
// Batch 2: Security & Compliance
use crate::services::aws::aws_control_plane::acm_control_plane::AcmControlPlane;
use crate::services::aws::aws_control_plane::cloudtrail_control_plane::CloudTrailControlPlane;
use crate::services::aws::aws_control_plane::config_control_plane::ConfigControlPlane;
use crate::services::aws::aws_control_plane::kms_control_plane::KmsControlPlane;
// Batch 3: Containers & Serverless
use crate::services::aws::aws_control_plane::apprunner_control_plane::AppRunnerControlPlane;
use crate::services::aws::aws_control_plane::batch_control_plane::BatchControlPlane;
use crate::services::aws::aws_control_plane::ecs_control_plane::EcsControlPlane;
use crate::services::aws::aws_control_plane::eks_control_plane::EksControlPlane;
// Batch 4: Management & Monitoring
use crate::services::aws::aws_control_plane::cloudwatch_control_plane::CloudWatchControlPlane;
use crate::services::aws::aws_control_plane::controltower_control_plane::ControlTowerControlPlane;
use crate::services::aws::aws_control_plane::ssm_control_plane::SsmControlPlane;
// Batch 5: Application Integration
use crate::services::aws::aws_control_plane::eventbridge_control_plane::EventBridgeControlPlane;
use crate::services::aws::aws_control_plane::ses_control_plane::SesControlPlane;
use crate::services::aws::aws_control_plane::stepfunctions_control_plane::StepFunctionsControlPlane;
// Batch 6: Analytics & Big Data
use crate::services::aws::aws_control_plane::athena_control_plane::AthenaControlPlane;
use crate::services::aws::aws_control_plane::emr_control_plane::EmrControlPlane;
use crate::services::aws::aws_control_plane::glue_control_plane::GlueControlPlane;
use crate::services::aws::aws_control_plane::redshift_control_plane::RedshiftControlPlane;
// Batch 7: Edge & DR
use crate::services::aws::aws_control_plane::backup_control_plane::BackupControlPlane;
use crate::services::aws::aws_control_plane::globalaccelerator_control_plane::GlobalAcceleratorControlPlane;
use crate::services::aws::aws_control_plane::waf_control_plane::WafControlPlane;
// Final Review Additions
use crate::services::aws::aws_control_plane::appsync_control_plane::AppSyncControlPlane;
use crate::services::aws::aws_control_plane::aurora_control_plane::AuroraControlPlane;
use crate::services::aws::aws_control_plane::autoscaling_control_plane::AutoScalingControlPlane;
use crate::services::aws::aws_control_plane::bedrock_control_plane::BedrockControlPlane;
use crate::services::aws::aws_control_plane::comprehend_control_plane::ComprehendControlPlane;
use crate::services::aws::aws_control_plane::computeoptimizer_control_plane::ComputeOptimizerControlPlane;
use crate::services::aws::aws_control_plane::connect_control_plane::ConnectControlPlane;
use crate::services::aws::aws_control_plane::datasync_control_plane::DataSyncControlPlane;
use crate::services::aws::aws_control_plane::dms_control_plane::DmsControlPlane;
use crate::services::aws::aws_control_plane::documentdb_control_plane::DocumentDbControlPlane;
use crate::services::aws::aws_control_plane::drs_control_plane::DrsControlPlane;
use crate::services::aws::aws_control_plane::elasticbeanstalk_control_plane::ElasticBeanstalkControlPlane;
use crate::services::aws::aws_control_plane::firehose_control_plane::FirehoseControlPlane;
use crate::services::aws::aws_control_plane::fsx_control_plane::FsxControlPlane;
use crate::services::aws::aws_control_plane::glacier_control_plane::GlacierControlPlane;
use crate::services::aws::aws_control_plane::guardduty_control_plane::GuardDutyControlPlane;
use crate::services::aws::aws_control_plane::health_control_plane::HealthControlPlane;
use crate::services::aws::aws_control_plane::inspector_control_plane::InspectorControlPlane;
use crate::services::aws::aws_control_plane::kinesisanalytics_control_plane::KinesisAnalyticsControlPlane;
use crate::services::aws::aws_control_plane::lakeformation_control_plane::LakeFormationControlPlane;
use crate::services::aws::aws_control_plane::lightsail_control_plane::LightsailControlPlane;
use crate::services::aws::aws_control_plane::macie_control_plane::MacieControlPlane;
use crate::services::aws::aws_control_plane::memorydb_control_plane::MemoryDbControlPlane;
use crate::services::aws::aws_control_plane::mgn_control_plane::MgnControlPlane;
use crate::services::aws::aws_control_plane::msk_control_plane::MskControlPlane;
use crate::services::aws::aws_control_plane::neptune_control_plane::NeptuneControlPlane;
use crate::services::aws::aws_control_plane::organizations_control_plane::OrganizationsControlPlane;
use crate::services::aws::aws_control_plane::privatelink_control_plane::PrivateLinkControlPlane;
use crate::services::aws::aws_control_plane::quicksight_control_plane::QuickSightControlPlane;
use crate::services::aws::aws_control_plane::resiliencehub_control_plane::ResilienceHubControlPlane;
use crate::services::aws::aws_control_plane::route53_control_plane::Route53ControlPlane;
use crate::services::aws::aws_control_plane::sagemaker_control_plane::SageMakerControlPlane;
use crate::services::aws::aws_control_plane::secretsmanager_control_plane::SecretsManagerControlPlane;
use crate::services::aws::aws_control_plane::securityhub_control_plane::SecurityHubControlPlane;
use crate::services::aws::aws_control_plane::servicecatalog_control_plane::ServiceCatalogControlPlane;
use crate::services::aws::aws_control_plane::shield_control_plane::ShieldControlPlane;
use crate::services::aws::aws_control_plane::storagegateway_control_plane::StorageGatewayControlPlane;
use crate::services::aws::aws_control_plane::textract_control_plane::TextractControlPlane;
use crate::services::aws::aws_control_plane::timestream_control_plane::TimestreamControlPlane;
use crate::services::aws::aws_control_plane::transitgateway_control_plane::TransitGatewayControlPlane;
use crate::services::aws::aws_control_plane::trustedadvisor_control_plane::TrustedAdvisorControlPlane;

use crate::services::aws::aws_types::resource_sync::{
    ResourceSyncRequest, ResourceSyncResponse, ResourceTypeSyncSummary,
};

// Helper function to convert StreamDescription to JSON
fn stream_description_to_json(stream_desc: &StreamDescription) -> Value {
    json!({
        "stream_name": stream_desc.stream_name(),
        "stream_arn": stream_desc.stream_arn(),
        "stream_status": stream_desc.stream_status().as_str(),
        "stream_mode_details": {
            "stream_mode": stream_desc.stream_mode_details().map(|smd| smd.stream_mode().as_str())
        },
        "shards": stream_desc.shards().len(), // Just return count for now
        "has_more_shards": stream_desc.has_more_shards(),
        "retention_period_hours": stream_desc.retention_period_hours(),
        "stream_creation_timestamp": None::<String>,
        "enhanced_monitoring": stream_desc.enhanced_monitoring().len(), // Just return count for now
        "encryption_type": stream_desc.encryption_type().map(|e| e.as_str()),
        "key_id": stream_desc.key_id()
    })
}

// Base control plane for AWS resources
#[async_trait::async_trait]
pub trait AwsControlPlaneTrait: Send + Sync {
    async fn list_all_regions(
        &self,
        aws_account_dto: &AwsAccountDto,
    ) -> Result<Vec<String>, AppError>;
    async fn sync_resources(
        &self,
        request: &ResourceSyncRequest,
    ) -> Result<ResourceSyncResponse, AppError>;
}

pub struct AwsControlPlane {
    aws_service: Arc<AwsService>,
}

#[async_trait::async_trait]
impl AwsControlPlaneTrait for AwsControlPlane {
    async fn list_all_regions(
        &self,
        aws_account_dto: &AwsAccountDto,
    ) -> Result<Vec<String>, AppError> {
        self.aws_service.list_all_regions(aws_account_dto).await
    }

    async fn sync_resources(
        &self,
        request: &ResourceSyncRequest,
    ) -> Result<ResourceSyncResponse, AppError> {
        self.sync_resources(request).await
    }
}

impl AwsControlPlane {
    pub fn new(aws_service: Arc<AwsService>) -> Self {
        Self { aws_service }
    }

    // Helper to expose region enumeration to callers without exposing inner service
    pub async fn list_all_regions(
        &self,
        aws_account_dto: &AwsAccountDto,
    ) -> Result<Vec<String>, AppError> {
        self.aws_service.list_all_regions(aws_account_dto).await
    }

    async fn sync_ec2_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing EC2 instances for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let ec2 = Ec2ControlPlane::new(self.aws_service.clone());
        ec2.sync_instances(&aws_account_dto, sync_id).await
    }

    async fn sync_s3_buckets(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing S3 buckets for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let s3 = S3ControlPlane::new(self.aws_service.clone());
        s3.sync_buckets(aws_account_dto, sync_id).await
    }

    async fn sync_rds_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing RDS instances for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let rds = RdsControlPlane::new(self.aws_service.clone());
        rds.sync_instances(&aws_account_dto, sync_id).await
    }

    async fn sync_dynamodb_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing DynamoDB tables for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let dynamodb = DynamoDbControlPlane::new(self.aws_service.clone());
        dynamodb.sync_tables(&aws_account_dto, sync_id).await
    }

    async fn sync_kinesis_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing Kinesis streams for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        kinesis.sync_streams(&aws_account_dto, sync_id).await
    }

    async fn sync_sqs_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing SQS queues for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let sqs = SqsControlPlane::new(self.aws_service.clone());
        sqs.sync_queues(&aws_account_dto, sync_id).await
    }

    async fn sync_elasticache_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing ElastiCache clusters for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let elasticache = ElasticacheControlPlane::new(self.aws_service.clone());
        elasticache.sync_clusters(&aws_account_dto, sync_id).await
    }

    async fn sync_vpc_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing VPC resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let vpc = VpcControlPlane::new(self.aws_service.clone());

        let mut all_resources = Vec::new();

        // Sync VPCs
        match vpc.sync_vpcs(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync VPCs: {}", e),
        }

        // Sync Subnets
        match vpc.sync_subnets(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Subnets: {}", e),
        }

        // Sync Security Groups
        match vpc.sync_security_groups(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Security Groups: {}", e),
        }

        // Sync Internet Gateways
        match vpc.sync_internet_gateways(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Internet Gateways: {}", e),
        }

        // Sync NAT Gateways
        match vpc.sync_nat_gateways(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync NAT Gateways: {}", e),
        }

        // Sync Route Tables
        match vpc.sync_route_tables(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Route Tables: {}", e),
        }

        // Sync Network ACLs
        match vpc.sync_network_acls(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Network ACLs: {}", e),
        }

        Ok(all_resources)
    }

    async fn sync_load_balancer_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing Load Balancer resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let load_balancer = LoadBalancerControlPlane::new(self.aws_service.clone());

        let mut all_resources = Vec::new();

        // Sync ALBs
        match load_balancer.sync_albs(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync ALBs: {}", e),
        }

        // Sync NLBs
        match load_balancer.sync_nlbs(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync NLBs: {}", e),
        }

        // Sync ELBs
        match load_balancer.sync_elbs(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync ELBs: {}", e),
        }

        Ok(all_resources)
    }

    async fn sync_ebs_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing EBS resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let ebs = EbsControlPlane::new(self.aws_service.clone());

        let mut all_resources = Vec::new();

        // Sync EBS Volumes
        match ebs.sync_volumes(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync EBS volumes: {}", e),
        }

        // Sync EBS Snapshots
        match ebs.sync_snapshots(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync EBS snapshots: {}", e),
        }

        Ok(all_resources)
    }

    async fn sync_efs_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing EFS resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let efs = EfsControlPlane::new(self.aws_service.clone());

        // Sync EFS File Systems
        efs.sync_file_systems(aws_account_dto, sync_id).await
    }

    async fn sync_cloudfront_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing CloudFront resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let cloudfront = CloudFrontControlPlane::new(self.aws_service.clone());
        let mut all_resources = Vec::new();

        // Sync CloudFront Distributions
        match cloudfront
            .sync_distributions(aws_account_dto, sync_id)
            .await
        {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync CloudFront distributions: {}", e),
        }

        // Sync CloudFront Functions
        match cloudfront.sync_functions(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync CloudFront Functions: {}", e),
        }

        Ok(all_resources)
    }

    async fn sync_sns_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        _sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing SNS topics for account: {}",
            &aws_account_dto.account_id
        );
        let sns = SnsControlPlane::new(self.aws_service.clone());
        sns.sync_topics(&aws_account_dto.account_id, aws_account_dto)
            .await
    }

    async fn sync_opensearch_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        _sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing OpenSearch domains for account: {}",
            &aws_account_dto.account_id
        );
        let opensearch = OpenSearchControlPlane::new(self.aws_service.clone());
        opensearch
            .sync_domains(&aws_account_dto.account_id, aws_account_dto)
            .await
    }

    async fn sync_api_gateway_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing API Gateway resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let api_gateway = ApiGatewayControlPlane::new(self.aws_service.clone());

        let mut all_resources = Vec::new();

        // Sync REST APIs
        match api_gateway.sync_rest_apis(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync REST APIs: {}", e),
        }

        // Sync Stages
        match api_gateway.sync_stages(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Stages: {}", e),
        }

        // Sync Resources
        match api_gateway.sync_resources(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Resources: {}", e),
        }

        // Sync Methods
        match api_gateway.sync_methods(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync Methods: {}", e),
        }

        Ok(all_resources)
    }

    async fn sync_iam_resources(
        &self,
        aws_account_dto: &AwsAccountDto,
        sync_id: Uuid,
    ) -> Result<Vec<AwsResourceModel>, AppError> {
        debug!(
            "Syncing IAM resources for account: {} with sync_id: {}",
            &aws_account_dto.account_id, sync_id
        );
        let iam = IamControlPlane::new(self.aws_service.clone());

        let mut all_resources = Vec::new();

        // Sync IAM Users
        match iam.sync_users(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync IAM Users: {}", e),
        }

        // Sync IAM Roles
        match iam.sync_roles(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync IAM Roles: {}", e),
        }

        // Sync IAM Policies
        match iam.sync_policies(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync IAM Policies: {}", e),
        }

        // Sync IAM Groups
        match iam.sync_groups(aws_account_dto, sync_id).await {
            Ok(resources) => all_resources.extend(resources),
            Err(e) => error!("Failed to sync IAM Groups: {}", e),
        }

        Ok(all_resources)
    }

    // Kinesis control plane operations
    pub async fn kinesis_create_stream(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisCreateStreamRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.create_stream(&aws_account_dto, request).await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_delete_stream(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisDeleteStreamRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.delete_stream(&aws_account_dto, request).await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_describe_stream(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisDescribeStreamRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.describe_stream(&aws_account_dto, request).await?;
        Ok(stream_description_to_json(&response))
    }

    pub async fn kinesis_list_streams(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisListStreamsRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.list_streams(&aws_account_dto, request).await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_describe_limits(
        &self,
        aws_account_dto: &AwsAccountDto,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.describe_limits(&aws_account_dto).await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_describe_stream_summary(
        &self,
        aws_account_dto: &AwsAccountDto,
        stream_name: &str,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let request = crate::services::aws::aws_types::kinesis::KinesisDescribeStreamRequest {
            stream_name: stream_name.to_string(),
        };
        let response = kinesis.describe_stream(&aws_account_dto, &request).await?;
        Ok(stream_description_to_json(&response))
    }

    pub async fn kinesis_update_shard_count(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisUpdateShardCountRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis
            .update_shard_count(&aws_account_dto, request)
            .await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_increase_retention_period(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisRetentionPeriodRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis
            .increase_stream_retention_period(&aws_account_dto, request)
            .await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_decrease_retention_period(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisRetentionPeriodRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis
            .decrease_stream_retention_period(&aws_account_dto, request)
            .await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_enable_enhanced_monitoring(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisEnhancedMonitoringRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis
            .enable_enhanced_monitoring(&aws_account_dto, request)
            .await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_disable_enhanced_monitoring(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisEnhancedMonitoringRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis
            .disable_enhanced_monitoring(&aws_account_dto, request)
            .await?;
        Ok(serde_json::to_value(response)?)
    }

    pub async fn kinesis_list_shards(
        &self,
        aws_account_dto: &AwsAccountDto,
        request: &crate::services::aws::aws_types::kinesis::KinesisListShardsRequest,
    ) -> Result<serde_json::Value, AppError> {
        let kinesis = KinesisControlPlane::new(self.aws_service.clone());
        let response = kinesis.list_shards(&aws_account_dto, request).await?;
        Ok(serde_json::to_value(response)?)
    }

    // Sync all resources for an account and region
    pub async fn sync_resources(
        &self,
        request: &ResourceSyncRequest,
    ) -> Result<ResourceSyncResponse, AppError> {
        let region = &request.region;
        // Build a rich AwsAccountDto carrying account_id, auth and region from the request
        let aws_account = AwsAccountDto {
            id: Uuid::new_v4(),
            account_id: request.account_id.clone(),
            account_name: request
                .profile
                .clone()
                .unwrap_or_else(|| "aws-account".to_string()),
            profile: request.profile.clone(),
            default_region: region.clone(),
            regions: None,
            use_role: request.use_role,
            role_arn: request.role_arn.clone(),
            external_id: request.external_id.clone(),
            has_access_key: request.access_key_id.is_some(),
            access_key_id: request.access_key_id.clone(),
            secret_access_key: request.secret_access_key.clone(),
            auth_type: "auto".to_string(),
            source_profile: None,
            sso_profile: None,
            web_identity_token_file: None,
            session_name: None,
            last_synced_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let aws_account_dto = &aws_account;

        debug!(
            "Sync Request with sync_id {}: {:?}",
            request.sync_id, request
        );
        debug!(
            "Syncing resources for AWS account: {:?} with sync_id: {}",
            aws_account_dto, request.sync_id
        );

        let resource_types = match &request.resource_types {
            Some(types) => types.clone(),
            None => vec![
                AwsResourceType::EC2Instance.to_string(),
                AwsResourceType::S3Bucket.to_string(),
                AwsResourceType::RdsInstance.to_string(),
                AwsResourceType::DynamoDbTable.to_string(),
                AwsResourceType::KinesisStream.to_string(),
                AwsResourceType::SqsQueue.to_string(),
                AwsResourceType::ElasticacheCluster.to_string(),
                AwsResourceType::IamUser.to_string(),
                AwsResourceType::IamRole.to_string(),
                AwsResourceType::IamPolicy.to_string(),
                AwsResourceType::IamGroup.to_string(),
                AwsResourceType::Vpc.to_string(),
                AwsResourceType::Subnet.to_string(),
                AwsResourceType::SecurityGroup.to_string(),
                AwsResourceType::InternetGateway.to_string(),
                AwsResourceType::NatGateway.to_string(),
                AwsResourceType::RouteTable.to_string(),
                AwsResourceType::NetworkAcl.to_string(),
                AwsResourceType::Alb.to_string(),
                AwsResourceType::Nlb.to_string(),
                AwsResourceType::Elb.to_string(),
                AwsResourceType::CloudFrontDistribution.to_string(),
                AwsResourceType::ApiGatewayRestApi.to_string(),
                AwsResourceType::ApiGatewayStage.to_string(),
                AwsResourceType::ApiGatewayResource.to_string(),
                AwsResourceType::ApiGatewayMethod.to_string(),
                AwsResourceType::EbsVolume.to_string(),
                AwsResourceType::EbsSnapshot.to_string(),
                AwsResourceType::EfsFileSystem.to_string(),
                AwsResourceType::SnsTopics.to_string(),
                AwsResourceType::OpenSearchDomain.to_string(),
                // Batch 2: Security & Compliance
                AwsResourceType::KmsKey.to_string(),
                AwsResourceType::AcmCertificate.to_string(),
                AwsResourceType::CloudTrailTrail.to_string(),
                AwsResourceType::ConfigRule.to_string(),
                // Batch 3: Containers & Serverless
                AwsResourceType::EcsCluster.to_string(),
                AwsResourceType::EksCluster.to_string(),
                AwsResourceType::AppRunnerService.to_string(),
                AwsResourceType::BatchComputeEnv.to_string(),
                // Batch 4: Management & Monitoring
                AwsResourceType::CloudWatchAlarm.to_string(),
                AwsResourceType::SsmDocument.to_string(),
                // Batch 5: Application Integration
                AwsResourceType::EventBridgeRule.to_string(),
                AwsResourceType::StepFunction.to_string(),
                AwsResourceType::SesIdentity.to_string(),
                AwsResourceType::AmazonMqBroker.to_string(),
                // Batch 6: Analytics & Big Data
                AwsResourceType::RedshiftCluster.to_string(),
                AwsResourceType::EmrCluster.to_string(),
                AwsResourceType::AthenaWorkgroup.to_string(),
                AwsResourceType::GlueDatabase.to_string(),
                // Batch 7: Edge & DR
                AwsResourceType::WafWebAcl.to_string(),
                AwsResourceType::ShieldProtection.to_string(),
                AwsResourceType::GlobalAccelerator.to_string(),
                AwsResourceType::BackupVault.to_string(),
                AwsResourceType::BackupPlan.to_string(),
                AwsResourceType::GlacierArchive.to_string(),
                AwsResourceType::StorageGateway.to_string(),
                AwsResourceType::ConnectInstance.to_string(),
                AwsResourceType::AppSyncApi.to_string(),
                AwsResourceType::KinesisAnalyticsApp.to_string(),
                // Batch 8: Compute Scaling
                AwsResourceType::AutoScalingGroup.to_string(),
                // Batch 9: Observability Depth
                AwsResourceType::CloudWatchMetric.to_string(),
                AwsResourceType::CloudWatchLogGroup.to_string(),
                // Batch 10: Networking, DNS & Secrets
                AwsResourceType::Route53HostedZone.to_string(),
                AwsResourceType::TransitGateway.to_string(),
                AwsResourceType::VpcEndpoint.to_string(),
                AwsResourceType::SecretsManagerSecret.to_string(),
                // Batch 11: Database Clusters, Streaming & Security Detection
                AwsResourceType::AuroraCluster.to_string(),
                AwsResourceType::MskCluster.to_string(),
                AwsResourceType::GuardDutyDetector.to_string(),
                AwsResourceType::SecurityHubHub.to_string(),
                AwsResourceType::InspectorAccountCoverage.to_string(),
                AwsResourceType::MacieAccount.to_string(),
                AwsResourceType::OrganizationsOrganization.to_string(),
                AwsResourceType::ControlTowerLandingZone.to_string(),
                AwsResourceType::ServiceCatalogPortfolio.to_string(),
                AwsResourceType::TrustedAdvisorAccount.to_string(),
                AwsResourceType::ComputeOptimizerAccount.to_string(),
                AwsResourceType::HealthAccount.to_string(),
                AwsResourceType::ResilienceHubAccount.to_string(),
                // Batch 12: Document DB, Graph DB & In-Memory DB
                AwsResourceType::DocumentDbCluster.to_string(),
                AwsResourceType::NeptuneCluster.to_string(),
                AwsResourceType::MemoryDbCluster.to_string(),
                // Batch 13: Platform, Data Movement & File Systems
                AwsResourceType::ElasticBeanstalkEnvironment.to_string(),
                AwsResourceType::DataSyncTask.to_string(),
                AwsResourceType::FsxFileSystem.to_string(),
                // Data, Streaming Delivery & Governance
                AwsResourceType::TimestreamTable.to_string(),
                AwsResourceType::FirehoseDeliveryStream.to_string(),
                AwsResourceType::LakeFormationDataLake.to_string(),
                // Simplified Compute
                AwsResourceType::LightsailResource.to_string(),
                // BI & Analytics Assets
                AwsResourceType::QuickSightAsset.to_string(),
                // AI & ML
                AwsResourceType::BedrockResource.to_string(),
                AwsResourceType::SageMakerResource.to_string(),
                AwsResourceType::TextractResource.to_string(),
                AwsResourceType::ComprehendResource.to_string(),
                // Migration & DR
                AwsResourceType::DmsResource.to_string(),
                AwsResourceType::MgnResource.to_string(),
                AwsResourceType::DrsResource.to_string(),
            ],
        };

        let mut summary = Vec::new();
        let mut total_resources = 0;

        let mut metrics = super::data_metrics::Collector::new();
        for resource_type in resource_types {
            // Note: The actual resource syncing will be handled by individual service modules
            // This provides the orchestration layer
            let result = match resource_type.as_str() {
                "EC2Instance" => {
                    self.sync_ec2_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "S3Bucket" => self.sync_s3_buckets(aws_account_dto, request.sync_id).await,
                "RdsInstance" => {
                    self.sync_rds_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "DynamoDbTable" => {
                    self.sync_dynamodb_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "KinesisStream" => {
                    self.sync_kinesis_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "SqsQueue" => {
                    self.sync_sqs_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "ElasticacheCluster" => {
                    self.sync_elasticache_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "IamUser" | "IamRole" | "IamPolicy" | "IamGroup" => {
                    self.sync_iam_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "Vpc" | "Subnet" | "SecurityGroup" | "InternetGateway" | "NatGateway"
                | "RouteTable" | "NetworkAcl" => {
                    self.sync_vpc_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "LambdaFunction" => {
                    let lambda = LambdaControlPlane::new(self.aws_service.clone());
                    lambda
                        .sync_functions(aws_account_dto, request.sync_id)
                        .await
                }
                "Alb" | "Nlb" | "Elb" => {
                    self.sync_load_balancer_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "EbsVolume" | "EbsSnapshot" => {
                    self.sync_ebs_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "EfsFileSystem" => {
                    self.sync_efs_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "CloudFrontDistribution" | "CloudFrontFunction" => {
                    self.sync_cloudfront_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "ApiGatewayRestApi" | "ApiGatewayStage" | "ApiGatewayResource"
                | "ApiGatewayMethod" => {
                    self.sync_api_gateway_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "SnsTopic" => {
                    self.sync_sns_resources(aws_account_dto, request.sync_id)
                        .await
                }
                "OpenSearchDomain" => {
                    self.sync_opensearch_resources(aws_account_dto, request.sync_id)
                        .await
                }
                // Batch 2: Security & Compliance
                "KmsKey" => {
                    let cp = KmsControlPlane::new(self.aws_service.clone());
                    cp.sync_keys(aws_account_dto, request.sync_id).await
                }
                "AcmCertificate" => {
                    let cp = AcmControlPlane::new(self.aws_service.clone());
                    cp.sync_certificates(aws_account_dto, request.sync_id).await
                }
                "CloudTrailTrail" => {
                    let cp = CloudTrailControlPlane::new(self.aws_service.clone());
                    cp.sync_trails(aws_account_dto, request.sync_id).await
                }
                "ConfigRule" => {
                    let cp = ConfigControlPlane::new(self.aws_service.clone());
                    cp.sync_rules(aws_account_dto, request.sync_id).await
                }
                // Batch 3: Containers & Serverless
                "EcsCluster" => {
                    let cp = EcsControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "EcsService" => {
                    let cp = EcsControlPlane::new(self.aws_service.clone());
                    cp.sync_services(aws_account_dto, request.sync_id).await
                }
                "EcsTask" => {
                    let cp = EcsControlPlane::new(self.aws_service.clone());
                    cp.sync_tasks(aws_account_dto, request.sync_id).await
                }
                "EksCluster" => {
                    let cp = EksControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "FargateProfile" => {
                    let cp = EksControlPlane::new(self.aws_service.clone());
                    cp.sync_fargate_profiles(aws_account_dto, request.sync_id)
                        .await
                }
                "AppRunnerService" => {
                    let cp = AppRunnerControlPlane::new(self.aws_service.clone());
                    cp.sync_services(aws_account_dto, request.sync_id).await
                }
                "BatchComputeEnv" => {
                    let cp = BatchControlPlane::new(self.aws_service.clone());
                    cp.sync_compute_envs(aws_account_dto, request.sync_id).await
                }
                // Batch 4: Management & Monitoring
                "CloudWatchAlarm" => {
                    let cp = CloudWatchControlPlane::new(self.aws_service.clone());
                    cp.sync_alarms(aws_account_dto, request.sync_id).await
                }
                "CloudWatchDashboard" => {
                    let cp = CloudWatchControlPlane::new(self.aws_service.clone());
                    cp.sync_dashboards(aws_account_dto, request.sync_id).await
                }
                "SsmDocument" => {
                    let cp = SsmControlPlane::new(self.aws_service.clone());
                    cp.sync_documents(aws_account_dto, request.sync_id).await
                }
                // Batch 5: Application Integration
                "EventBridgeRule" => {
                    let cp = EventBridgeControlPlane::new(self.aws_service.clone());
                    cp.sync_rules(aws_account_dto, request.sync_id).await
                }
                "StepFunction" => {
                    let cp = StepFunctionsControlPlane::new(self.aws_service.clone());
                    cp.sync_state_machines(aws_account_dto, request.sync_id)
                        .await
                }
                "AmazonMqBroker" => {
                    let cp = AmazonMqControlPlane::new(self.aws_service.clone());
                    cp.sync_brokers(aws_account_dto, request.sync_id).await
                }
                "SesIdentity" => {
                    let cp = SesControlPlane::new(self.aws_service.clone());
                    cp.sync_identities(aws_account_dto, request.sync_id).await
                }
                // Batch 6: Analytics & Big Data
                "RedshiftCluster" => {
                    let cp = RedshiftControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "EmrCluster" => {
                    let cp = EmrControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "AthenaWorkgroup" => {
                    let cp = AthenaControlPlane::new(self.aws_service.clone());
                    cp.sync_workgroups(aws_account_dto, request.sync_id).await
                }
                "GlueDatabase" => {
                    let cp = GlueControlPlane::new(self.aws_service.clone());
                    cp.sync_databases(aws_account_dto, request.sync_id).await
                }
                // Batch 7: Edge & DR
                "WafWebAcl" => {
                    let cp = WafControlPlane::new(self.aws_service.clone());
                    cp.sync_web_acls(aws_account_dto, request.sync_id).await
                }
                "ShieldProtection" => {
                    let cp = ShieldControlPlane::new(self.aws_service.clone());
                    cp.sync_protections(aws_account_dto, request.sync_id).await
                }
                "GlobalAccelerator" => {
                    let cp = GlobalAcceleratorControlPlane::new(self.aws_service.clone());
                    cp.sync_accelerators(aws_account_dto, request.sync_id).await
                }
                "BackupVault" | "BackupPlan" => {
                    let cp = BackupControlPlane::new(self.aws_service.clone());
                    cp.sync_vaults(aws_account_dto, request.sync_id).await
                }
                "GlacierArchive" => {
                    let cp = GlacierControlPlane::new(self.aws_service.clone());
                    cp.sync_vaults(aws_account_dto, request.sync_id).await
                }
                "StorageGateway" => {
                    let cp = StorageGatewayControlPlane::new(self.aws_service.clone());
                    cp.sync_gateways(aws_account_dto, request.sync_id).await
                }
                "ConnectInstance" => {
                    let cp = ConnectControlPlane::new(self.aws_service.clone());
                    cp.sync_instances(aws_account_dto, request.sync_id).await
                }
                "AppSyncApi" => {
                    let cp = AppSyncControlPlane::new(self.aws_service.clone());
                    cp.sync_apis(aws_account_dto, request.sync_id).await
                }
                "KinesisAnalyticsApp" => {
                    let cp = KinesisAnalyticsControlPlane::new(self.aws_service.clone());
                    cp.sync_applications(aws_account_dto, request.sync_id).await
                }
                // Batch 8: Compute Scaling
                "AutoScalingGroup" => {
                    let cp = AutoScalingControlPlane::new(self.aws_service.clone());
                    cp.sync_auto_scaling_groups(aws_account_dto, request.sync_id)
                        .await
                }
                // Batch 9: Observability Depth
                "CloudWatchMetric" => {
                    let cp = CloudWatchControlPlane::new(self.aws_service.clone());
                    cp.sync_metrics(aws_account_dto, request.sync_id).await
                }
                "CloudWatchLogGroup" => {
                    let cp = CloudWatchControlPlane::new(self.aws_service.clone());
                    cp.sync_log_groups(aws_account_dto, request.sync_id).await
                }
                // Batch 10: Networking, DNS & Secrets
                "Route53HostedZone" => {
                    let cp = Route53ControlPlane::new(self.aws_service.clone());
                    cp.sync_hosted_zones(aws_account_dto, request.sync_id).await
                }
                "TransitGateway" => {
                    let cp = TransitGatewayControlPlane::new(self.aws_service.clone());
                    cp.sync_transit_gateways(aws_account_dto, request.sync_id)
                        .await
                }
                "VpcEndpoint" => {
                    let cp = PrivateLinkControlPlane::new(self.aws_service.clone());
                    cp.sync_vpc_endpoints(aws_account_dto, request.sync_id)
                        .await
                }
                "SecretsManagerSecret" => {
                    let cp = SecretsManagerControlPlane::new(self.aws_service.clone());
                    cp.sync_secrets(aws_account_dto, request.sync_id).await
                }
                // Batch 11: Database Clusters, Streaming & Security Detection
                "AuroraCluster" => {
                    let cp = AuroraControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "MskCluster" => {
                    let cp = MskControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "GuardDutyDetector" => {
                    let cp = GuardDutyControlPlane::new(self.aws_service.clone());
                    cp.sync_detectors(aws_account_dto, request.sync_id).await
                }
                "SecurityHubHub" => {
                    let cp = SecurityHubControlPlane::new(self.aws_service.clone());
                    cp.sync_hubs(aws_account_dto, request.sync_id).await
                }
                "InspectorAccountCoverage" => {
                    let cp = InspectorControlPlane::new(self.aws_service.clone());
                    cp.sync_account_coverage(aws_account_dto, request.sync_id)
                        .await
                }
                "MacieAccount" => {
                    let cp = MacieControlPlane::new(self.aws_service.clone());
                    cp.sync_account(aws_account_dto, request.sync_id).await
                }
                "OrganizationsOrganization" => {
                    let cp = OrganizationsControlPlane::new(self.aws_service.clone());
                    cp.sync_organization(aws_account_dto, request.sync_id).await
                }
                "ControlTowerLandingZone" => {
                    let cp = ControlTowerControlPlane::new(self.aws_service.clone());
                    cp.sync_landing_zones(aws_account_dto, request.sync_id)
                        .await
                }
                "ServiceCatalogPortfolio" => {
                    let cp = ServiceCatalogControlPlane::new(self.aws_service.clone());
                    cp.sync_portfolios(aws_account_dto, request.sync_id).await
                }
                "TrustedAdvisorAccount" => {
                    let cp = TrustedAdvisorControlPlane::new(self.aws_service.clone());
                    cp.sync_accounts(aws_account_dto, request.sync_id).await
                }
                "ComputeOptimizerAccount" => {
                    let cp = ComputeOptimizerControlPlane::new(self.aws_service.clone());
                    cp.sync_accounts(aws_account_dto, request.sync_id).await
                }
                "HealthAccount" => {
                    let cp = HealthControlPlane::new(self.aws_service.clone());
                    cp.sync_accounts(aws_account_dto, request.sync_id).await
                }
                "ResilienceHubAccount" => {
                    let cp = ResilienceHubControlPlane::new(self.aws_service.clone());
                    cp.sync_accounts(aws_account_dto, request.sync_id).await
                }
                // Batch 12: Document DB, Graph DB & In-Memory DB
                "DocumentDbCluster" => {
                    let cp = DocumentDbControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "NeptuneCluster" => {
                    let cp = NeptuneControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                "MemoryDbCluster" => {
                    let cp = MemoryDbControlPlane::new(self.aws_service.clone());
                    cp.sync_clusters(aws_account_dto, request.sync_id).await
                }
                // Batch 13: Platform, Data Movement & File Systems
                "ElasticBeanstalkEnvironment" => {
                    let cp = ElasticBeanstalkControlPlane::new(self.aws_service.clone());
                    cp.sync_environments(aws_account_dto, request.sync_id).await
                }
                "DataSyncTask" => {
                    let cp = DataSyncControlPlane::new(self.aws_service.clone());
                    cp.sync_tasks(aws_account_dto, request.sync_id).await
                }
                "FsxFileSystem" => {
                    let cp = FsxControlPlane::new(self.aws_service.clone());
                    cp.sync_file_systems(aws_account_dto, request.sync_id).await
                }
                // Data, Streaming Delivery & Governance
                "TimestreamTable" => {
                    let cp = TimestreamControlPlane::new(self.aws_service.clone());
                    cp.sync_tables(aws_account_dto, request.sync_id).await
                }
                "FirehoseDeliveryStream" => {
                    let cp = FirehoseControlPlane::new(self.aws_service.clone());
                    cp.sync_delivery_streams(aws_account_dto, request.sync_id)
                        .await
                }
                "LakeFormationDataLake" => {
                    let cp = LakeFormationControlPlane::new(self.aws_service.clone());
                    cp.sync_data_lake_resources(aws_account_dto, request.sync_id)
                        .await
                }
                // Simplified Compute
                "LightsailResource" => {
                    let cp = LightsailControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                // BI & Analytics Assets
                "QuickSightAsset" => {
                    let cp = QuickSightControlPlane::new(self.aws_service.clone());
                    cp.sync_assets(aws_account_dto, request.sync_id).await
                }
                // Migration & DR
                "DmsResource" => {
                    let cp = DmsControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "MgnResource" => {
                    let cp = MgnControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "DrsResource" => {
                    let cp = DrsControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "BedrockResource" => {
                    let cp = BedrockControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "SageMakerResource" => {
                    let cp = SageMakerControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "TextractResource" => {
                    let cp = TextractControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                "ComprehendResource" => {
                    let cp = ComprehendControlPlane::new(self.aws_service.clone());
                    cp.sync_resources(aws_account_dto, request.sync_id).await
                }
                _ => Ok(vec![]),
            };

            match result {
                Ok(resources) => {
                    let mut samples = metrics
                        .collect(&self.aws_service, aws_account_dto, &resources)
                        .await;
                    for (index, resource) in resources.iter().enumerate() {
                        // Keep the series out of the generic cloud inventory projection.
                        let mut resource_data = resource.resource_data.clone();
                        if let (Some(fields), Some(series)) =
                            (resource_data.as_object_mut(), samples.remove(&index))
                        {
                            fields.insert("metric_samples".into(), Value::Object(series));
                        }
                        let resource_dto = AwsResourceDto {
                            id: Some(resource.id),
                            sync_id: Some(request.sync_id),
                            account_id: resource.account_id.clone(),
                            profile: resource.profile.clone(),
                            region: resource.region.clone(),
                            resource_type: resource.resource_type.clone(),
                            resource_id: resource.resource_id.clone(),
                            arn: resource.arn.clone(),
                            name: resource.name.clone(),
                            tags: resource.tags.clone(),
                            resource_data,
                        };

                        // Always insert a new row per sync; schema prevents dupes per (sync_id, arn)
                        let _ = self
                            .aws_service
                            .aws_resource_repo
                            .create(&resource_dto)
                            .await;

                        // Dual-write to cloud_resources (unified table)
                        let cloud_dto = CloudResourceDto {
                            id: None,
                            sync_id: request.sync_id,
                            provider: "aws".to_string(),
                            account_id: resource.account_id.clone(),
                            region: resource.region.clone(),
                            resource_type: resource.resource_type.clone(),
                            resource_id: resource.resource_id.clone(),
                            arn_or_uri: Some(resource.arn.clone()),
                            name: resource.name.clone(),
                            tags: resource.tags.clone(),
                            resource_data: resource.resource_data.clone(),
                        };
                        let _ = self
                            .aws_service
                            .cloud_resource_repo
                            .create(&cloud_dto)
                            .await;
                    }

                    summary.push(ResourceTypeSyncSummary {
                        resource_type: resource_type.clone(),
                        count: resources.len(),
                        status: "success".to_string(),
                        details: None,
                    });
                    total_resources += resources.len();
                    info!(
                        "Successfully synced {} {} resources for sync_id: {}",
                        resources.len(),
                        resource_type,
                        request.sync_id
                    );
                }
                Err(e) => {
                    error!(
                        "Failed to sync {} resources for sync_id: {}: {}",
                        resource_type, request.sync_id, e
                    );
                    summary.push(ResourceTypeSyncSummary {
                        resource_type: resource_type.clone(),
                        count: 0,
                        status: "error".to_string(),
                        details: Some(e.to_string()),
                    });
                }
            }
        }

        info!(
            "Completed sync for sync_id: {} - {} total resources synced",
            request.sync_id, total_resources
        );
        Ok(ResourceSyncResponse {
            summary,
            total_resources,
            sync_time: Utc::now().to_rfc3339(),
        })
    }
}
