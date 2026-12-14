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
use crate::models::cluster::CreateKafkaClusterRequest;
use crate::models::cluster::KafkaClusterConfig;
use crate::repositories::cluster::ClusterRepository;
use rdkafka::admin::{AdminClient, AdminOptions, NewTopic, TopicReplication};
use rdkafka::config::ClientConfig;
use rdkafka::consumer::{CommitMode, Consumer, StreamConsumer};
use rdkafka::message::{Header, Headers, Message, OwnedHeaders};
use rdkafka::producer::{FutureProducer, FutureRecord, Producer};
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use uuid::Uuid;

// Compression and filesystem imports
use crc32fast::Hasher as Crc32Hasher;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use snap::read::FrameDecoder as SnapDecoder;
use snap::write::FrameEncoder as SnapEncoder;
use std::path::PathBuf;
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use walkdir::WalkDir;

use lazy_static::lazy_static;
use prometheus::{register_int_counter_vec, register_int_gauge_vec, IntCounterVec, IntGaugeVec};

lazy_static! {
    pub static ref KAFKA_MESSAGES_PRODUCED: IntCounterVec = register_int_counter_vec!(
        "kafka_messages_produced_total",
        "Total number of Kafka messages produced",
        &["cluster_id", "topic"]
    )
    .unwrap();
    pub static ref KAFKA_MESSAGES_CONSUMED: IntCounterVec = register_int_counter_vec!(
        "kafka_messages_consumed_total",
        "Total number of Kafka messages consumed",
        &["cluster_id", "topic"]
    )
    .unwrap();
    pub static ref KAFKA_OPERATION_ERRORS: IntCounterVec = register_int_counter_vec!(
        "kafka_operation_errors_total",
        "Total number of Kafka operation errors",
        &["cluster_id", "operation"]
    )
    .unwrap();
    pub static ref KAFKA_ACTIVE_CONNECTIONS: IntGaugeVec = register_int_gauge_vec!(
        "kafka_active_connections",
        "Number of active connections",
        &["cluster_id"]
    )
    .unwrap();
}

mod admin;
mod backup_restore;
mod migration_drain;
mod produce_consume;
mod storage;
mod types;

pub use storage::*;
pub use types::*;

#[derive(Debug)]
pub struct KafkaService {
    cluster_repository: Arc<ClusterRepository>,
    metrics: Arc<Mutex<KafkaMetrics>>,
}

impl KafkaService {
    pub fn new(cluster_repository: Arc<ClusterRepository>) -> Self {
        Self {
            cluster_repository,
            metrics: Arc::new(Mutex::new(KafkaMetrics {
                messages_produced: 0,
                messages_consumed: 0,
                errors_count: 0,
                avg_response_time_ms: 0.0,
                last_health_check: 0,
                active_connections: 0,
                // Backup and restore metrics
                backups_created: 0,
                backups_restored: 0,
                messages_backed_up: 0,
                messages_restored: 0,
                total_backup_size_bytes: 0,
                total_restore_size_bytes: 0,
                backup_errors: 0,
                restore_errors: 0,
                avg_backup_duration_ms: 0.0,
                avg_restore_duration_ms: 0.0,
                active_backups: 0,
                active_restores: 0,
                // Migration metrics
                migrations_completed: 0,
                messages_migrated: 0,
                migration_errors: 0,
                avg_migration_duration_ms: 0.0,
                // Queue drain metrics
                drain_operations: 0,
                drain_success_rate: 0.0,
                avg_drain_duration_ms: 0.0,
            })),
        }
    }

    // Get current metrics
    pub fn get_metrics(&self) -> Result<KafkaMetrics, AppError> {
        let metrics = self
            .metrics
            .lock()
            .map_err(|e| AppError::Internal(format!("Failed to lock metrics: {}", e)))?;
        Ok(KafkaMetrics {
            messages_produced: metrics.messages_produced,
            messages_consumed: metrics.messages_consumed,
            errors_count: metrics.errors_count,
            avg_response_time_ms: metrics.avg_response_time_ms,
            last_health_check: metrics.last_health_check,
            active_connections: metrics.active_connections,
            // Backup and restore metrics
            backups_created: metrics.backups_created,
            backups_restored: metrics.backups_restored,
            messages_backed_up: metrics.messages_backed_up,
            messages_restored: metrics.messages_restored,
            total_backup_size_bytes: metrics.total_backup_size_bytes,
            total_restore_size_bytes: metrics.total_restore_size_bytes,
            backup_errors: metrics.backup_errors,
            restore_errors: metrics.restore_errors,
            avg_backup_duration_ms: metrics.avg_backup_duration_ms,
            avg_restore_duration_ms: metrics.avg_restore_duration_ms,
            active_backups: metrics.active_backups,
            active_restores: metrics.active_restores,
            // Migration metrics
            migrations_completed: metrics.migrations_completed,
            messages_migrated: metrics.messages_migrated,
            migration_errors: metrics.migration_errors,
            avg_migration_duration_ms: metrics.avg_migration_duration_ms,
            // Queue drain metrics
            drain_operations: metrics.drain_operations,
            drain_success_rate: metrics.drain_success_rate,
            avg_drain_duration_ms: metrics.avg_drain_duration_ms,
        })
    }

    // Update metrics helper
    fn update_metrics(&self, operation: &str, duration_ms: f64, success: bool) {
        if let Ok(mut metrics) = self.metrics.lock() {
            match operation {
                "backup" => {
                    if success {
                        metrics.backups_created += 1;
                        metrics.avg_backup_duration_ms =
                            (metrics.avg_backup_duration_ms + duration_ms) / 2.0;
                    } else {
                        metrics.backup_errors += 1;
                    }
                }
                "restore" => {
                    if success {
                        metrics.backups_restored += 1;
                        metrics.avg_restore_duration_ms =
                            (metrics.avg_restore_duration_ms + duration_ms) / 2.0;
                    } else {
                        metrics.restore_errors += 1;
                    }
                }
                "migrate" => {
                    if success {
                        metrics.migrations_completed += 1;
                        metrics.avg_migration_duration_ms =
                            (metrics.avg_migration_duration_ms + duration_ms) / 2.0;
                    } else {
                        metrics.migration_errors += 1;
                    }
                }
                "drain" => {
                    metrics.drain_operations += 1;
                    if success {
                        metrics.drain_success_rate = (metrics.drain_success_rate + 1.0) / 2.0;
                        metrics.avg_drain_duration_ms =
                            (metrics.avg_drain_duration_ms + duration_ms) / 2.0;
                    } else {
                        metrics.drain_success_rate = (metrics.drain_success_rate + 0.0) / 2.0;
                    }
                }
                _ => {
                    // Update general metrics
                    if !success {
                        metrics.errors_count += 1;
                    }
                    // Update average response time (simple moving average)
                    let current_avg = metrics.avg_response_time_ms;
                    metrics.avg_response_time_ms = (current_avg + duration_ms) / 2.0;
                }
            }
        }

        info!(
            "Kafka operation '{}' completed in {:.2}ms, success: {}",
            operation, duration_ms, success
        );
    }

    // Update backup-specific metrics
    fn update_backup_metrics(&self, messages_count: u64, data_size: u64) {
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.messages_backed_up += messages_count;
            metrics.total_backup_size_bytes += data_size;
            metrics.active_backups += 1;
        }
    }

    // Update restore-specific metrics
    fn update_restore_metrics(&self, messages_count: u64, data_size: u64) {
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.messages_restored += messages_count;
            metrics.total_restore_size_bytes += data_size;
            metrics.active_restores += 1;
        }
    }

    // Update migration-specific metrics
    fn update_migration_metrics(&self, messages_count: u64) {
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.messages_migrated += messages_count;
        }
    }

    // Get a Kafka cluster configuration by ID or name
    pub async fn get_cluster(
        &self,
        id: &str,
        config: &crate::config::Config,
    ) -> Result<KafkaClusterConfig, AppError> {
        // First try to find as a stored cluster in the database
        if let Ok(cluster_id) = Uuid::parse_str(id) {
            let stored_cluster = self.cluster_repository.find_by_id(cluster_id).await?;
            if let Some(cluster) = stored_cluster {
                // Convert from stored cluster to KafkaClusterConfig
                let mut kafka_config: KafkaClusterConfig = serde_json::from_value(cluster.config)
                    .map_err(|e| {
                    AppError::Validation(format!("Invalid cluster configuration: {}", e))
                })?;

                // Decrypt password if it exists
                if let Some(pwd) = &kafka_config.sasl_password {
                    if !pwd.is_empty() {
                        kafka_config.sasl_password = Some(crate::utils::encryption::decrypt(pwd)?);
                    }
                }

                return Ok(kafka_config);
            }
        }

        // If not found in database or not a valid UUID, look in configuration
        config
            .kafka
            .clusters
            .iter()
            .find(|c| c.name == id)
            .map(|c| KafkaClusterConfig {
                bootstrap_servers: c.bootstrap_servers.clone(),
                sasl_username: c.sasl_username.clone(),
                sasl_password: c.sasl_password.clone(),
                sasl_mechanism: c.sasl_mechanism.clone(),
                security_protocol: c.security_protocol.clone(),
            })
            .ok_or_else(|| AppError::NotFound(format!("Kafka cluster with ID {} not found", id)))
    }

    // Create a new Kafka cluster
    pub async fn create_cluster(
        &self,
        request: &CreateKafkaClusterRequest,
        user_id: &str,
    ) -> Result<serde_json::Value, AppError> {
        // Create the cluster in the database
        let cluster = self
            .cluster_repository
            .create_kafka_cluster(request, user_id)
            .await?;

        Ok(serde_json::json!({
            "id": cluster.id,
            "name": cluster.name,
            "cluster_type": cluster.cluster_type,
            "message": "Kafka cluster created successfully"
        }))
    }

    // List all Kafka clusters
    pub async fn list_clusters(&self) -> Result<Vec<serde_json::Value>, AppError> {
        let stored_clusters = self.cluster_repository.find_by_type("kafka").await?;

        let clusters: Vec<serde_json::Value> = stored_clusters
            .iter()
            .map(|cluster| {
                // Parse the config to extract bootstrap servers
                let bootstrap_servers = if let Some(config) = cluster.config.as_object() {
                    config
                        .get("bootstrap_servers")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str())
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                } else {
                    vec![]
                };

                serde_json::json!({
                    "id": cluster.id,
                    "name": cluster.name,
                    "bootstrap_servers": bootstrap_servers,
                    "status": cluster.status,
                    "created_at": cluster.created_at,
                    "last_connected_at": cluster.last_connected_at
                })
            })
            .collect();

        Ok(clusters)
    }

    // Build Kafka client configuration
    fn build_client_config(&self, cluster: &KafkaClusterConfig) -> ClientConfig {
        let mut client_config = ClientConfig::new();

        // Set bootstrap servers (allow environment variable override for Docker/container environments)
        let bootstrap_servers = if let Ok(env_brokers) = std::env::var("KAFKA_BROKERS") {
            env_brokers
        } else {
            cluster.bootstrap_servers.join(",")
        };
        client_config.set("bootstrap.servers", &bootstrap_servers);

        // Set security settings if present
        if let (Some(username), Some(password)) = (&cluster.sasl_username, &cluster.sasl_password) {
            client_config.set("sasl.username", username);
            client_config.set("sasl.password", password);

            if let Some(mechanism) = &cluster.sasl_mechanism {
                client_config.set("sasl.mechanism", mechanism);
            }

            client_config.set("security.protocol", &cluster.security_protocol);
        } else {
            client_config.set("security.protocol", &cluster.security_protocol);
        }

        // Common settings for resilience in a web context
        client_config.set("request.timeout.ms", "10000");
        client_config.set("message.timeout.ms", "15000");
        client_config.set("socket.timeout.ms", "10000");
        client_config.set("metadata.request.timeout.ms", "10000");
        client_config.set("message.send.max.retries", "3");
        client_config.set("retry.backoff.ms", "500");

        client_config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::repositories::cluster::ClusterRepository;
    use sea_orm::DatabaseConnection;
    use std::sync::Arc;

    #[tokio::test]
    async fn test_cluster_update_validation() {
        // Create mock database connection and config for testing
        let db = Arc::new(DatabaseConnection::default());
        let config = Config::default();
        let cluster_repo = Arc::new(ClusterRepository::new(db, config));
        let kafka_service = KafkaService::new(cluster_repo);

        let update_req = ClusterUpdateRequest {
            name: Some("updated-cluster".to_string()),
            bootstrap_servers: Some(vec!["localhost:9092".to_string()]),
            sasl_username: None,
            sasl_password: None,
            sasl_mechanism: None,
            security_protocol: Some("PLAINTEXT".to_string()),
        };

        // Test validation
        let validation_result = kafka_service.validate_cluster_update(&update_req);
        assert!(validation_result.is_ok());
    }

    #[tokio::test]
    async fn test_invalid_bootstrap_servers() {
        // Create mock database connection and config for testing
        let db = Arc::new(DatabaseConnection::default());
        let config = Config::default();
        let cluster_repo = Arc::new(ClusterRepository::new(db, config));
        let kafka_service = KafkaService::new(cluster_repo);

        let update_req = ClusterUpdateRequest {
            name: None,
            bootstrap_servers: Some(vec!["invalid-server".to_string()]), // Missing port
            sasl_username: None,
            sasl_password: None,
            sasl_mechanism: None,
            security_protocol: None,
        };

        let validation_result = kafka_service.validate_cluster_update(&update_req);
        assert!(validation_result.is_err());
        if let Err(AppError::Validation(msg)) = validation_result {
            assert!(msg.contains("Invalid bootstrap server format"));
        }
    }

    #[tokio::test]
    async fn test_invalid_security_protocol() {
        // Create mock database connection and config for testing
        let db = Arc::new(DatabaseConnection::default());
        let config = Config::default();
        let cluster_repo = Arc::new(ClusterRepository::new(db, config));
        let kafka_service = KafkaService::new(cluster_repo);

        let update_req = ClusterUpdateRequest {
            name: None,
            bootstrap_servers: None,
            sasl_username: None,
            sasl_password: None,
            sasl_mechanism: None,
            security_protocol: Some("INVALID_PROTOCOL".to_string()),
        };

        let validation_result = kafka_service.validate_cluster_update(&update_req);
        assert!(validation_result.is_err());
        if let Err(AppError::Validation(msg)) = validation_result {
            assert!(msg.contains("Invalid security protocol"));
        }
    }
}
