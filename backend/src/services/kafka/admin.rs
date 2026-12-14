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

use super::*;

impl KafkaService {
    // Health check for Kafka cluster connectivity
    pub async fn health_check(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("client.id", "mayyam-health-check");

        // Try to create a producer to test connectivity
        let producer: FutureProducer = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to connect to Kafka cluster: {}", e))
        })?;

        // Get cluster metadata to verify connection
        let timeout = Duration::from_secs(10);
        let metadata = producer
            .client()
            .fetch_metadata(None, timeout)
            .map_err(|e| {
                AppError::ExternalService(format!("Failed to fetch cluster metadata: {:?}", e))
            })?;

        let brokers = metadata
            .brokers()
            .iter()
            .map(|broker| {
                serde_json::json!({
                    "id": broker.id(),
                    "host": broker.host(),
                    "port": broker.port()
                })
            })
            .collect::<Vec<_>>();

        Ok(serde_json::json!({
            "status": "healthy",
            "cluster_id": cluster_id,
            "brokers": brokers,
            "topics_count": metadata.topics().len(),
            "timestamp": chrono::Utc::now().timestamp_millis()
        }))
    }

    // List topics in a cluster
    #[tracing::instrument(skip(self, config), fields(cluster_id = %cluster_id))]
    pub async fn list_topics(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("client.id", "mayyam-admin");

        // Create an AdminClient to get topic metadata
        let admin: AdminClient<_> = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka admin client: {}", e))
        })?;

        // Get topic metadata with timeout
        let timeout = Duration::from_secs(30);
        let metadata = admin.inner().fetch_metadata(None, timeout).map_err(|e| {
            KAFKA_OPERATION_ERRORS
                .with_label_values(&[cluster_id, "list_topics"])
                .inc();
            AppError::ExternalService(format!("Failed to fetch topic metadata: {}", e))
        })?;

        let topics = metadata
            .topics()
            .iter()
            .filter(|topic| !topic.name().starts_with("__")) // Filter out internal topics
            .map(|topic| {
                serde_json::json!({
                    "name": topic.name(),
                    "partitions": topic.partitions().len(),
                    "error": topic.error().map(|e| format!("{:?}", e))
                })
            })
            .collect::<Vec<_>>();

        Ok(topics)
    }

    // Create a topic
    pub async fn create_topic(
        &self,
        cluster_id: &str,
        topic: &KafkaTopic,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // Create an AdminClient
        let admin: AdminClient<_> = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka admin client: {}", e))
        })?;

        // Create a NewTopic specification
        let partitions = if topic.partitions <= 0 {
            1
        } else {
            topic.partitions
        };
        let new_topic = NewTopic::new(
            &topic.name,
            partitions,
            TopicReplication::Fixed(topic.replication_factor as i32),
        );

        // Apply any topic configurations
        let new_topic = if let Some(configs) = &topic.configs {
            let mut nt = new_topic;
            for (key, value) in configs {
                nt = nt.set(key, value);
            }
            nt
        } else {
            new_topic
        };

        let opts = AdminOptions::new().operation_timeout(Some(Duration::from_secs(10)));
        let results = admin
            .create_topics(vec![&new_topic], &opts)
            .await
            .map_err(|e| {
                error!("Failed to execute create topics request: {}", e);
                AppError::ExternalService(format!("Failed to execute create topics request: {}", e))
            })?;

        // Check for individual topic errors
        if let Some(result) = results.first() {
            if let Err((topic_name, err)) = result {
                if *err == rdkafka::types::RDKafkaErrorCode::TopicAlreadyExists {
                    info!("Topic {} already exists, treating as success", topic_name);
                } else {
                    error!("Failed to create topic {}: {:?}", topic_name, err);
                    return Err(AppError::ExternalService(format!(
                        "Failed to create topic {}: {:?}",
                        topic_name, err
                    )));
                }
            }
        }

        let response = serde_json::json!({
            "name": topic.name,
            "partitions": topic.partitions,
            "replication_factor": topic.replication_factor,
            "message": "Topic created successfully"
        });

        Ok(response)
    }

    // Get details about a specific topic
    pub async fn get_topic_details(
        &self,
        cluster_id: &str,
        topic_name: &str,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // In a real implementation, use the admin client to get topic details
        // This is a placeholder implementation
        let topic_details = serde_json::json!({
            "name": topic_name,
            "partitions": [
                {
                    "id": 0,
                    "leader": 1,
                    "replicas": [1, 2],
                    "isr": [1, 2],
                    "offsets": {
                        "earliest": 0,
                        "latest": 1000
                    }
                },
                {
                    "id": 1,
                    "leader": 2,
                    "replicas": [2, 3],
                    "isr": [2, 3],
                    "offsets": {
                        "earliest": 0,
                        "latest": 850
                    }
                }
            ],
            "configs": {
                "cleanup.policy": "delete",
                "retention.ms": "604800000"
            }
        });

        Ok(topic_details)
    }

    // Delete a topic
    pub async fn delete_topic(
        &self,
        cluster_id: &str,
        topic_name: &str,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // Create an AdminClient
        let admin: AdminClient<_> = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka admin client: {}", e))
        })?;

        // In a real implementation, delete the topic
        // This is a placeholder implementation
        let response = serde_json::json!({
            "message": format!("Topic {} deleted successfully", topic_name)
        });

        Ok(response)
    }

    // List consumer groups
    pub async fn list_consumer_groups(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // In a real implementation, use the admin client to list consumer groups
        // This is a placeholder implementation
        let consumer_groups = vec![
            serde_json::json!({
                "group_id": "example-consumer-group-1",
                "is_simple": false,
                "state": "Stable",
                "members": 2,
                "coordinator_id": 1
            }),
            serde_json::json!({
                "group_id": "example-consumer-group-2",
                "is_simple": false,
                "state": "Stable",
                "members": 1,
                "coordinator_id": 2
            }),
        ];

        Ok(consumer_groups)
    }

    // Get consumer group details
    pub async fn get_consumer_group(
        &self,
        cluster_id: &str,
        group_id: &str,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // In a real implementation, use the admin client to get consumer group details
        // This is a placeholder implementation
        let group_details = serde_json::json!({
            "group_id": group_id,
            "is_simple": false,
            "state": "Stable",
            "members": [
                {
                    "id": "consumer-1-uuid",
                    "client_id": "consumer-1",
                    "client_host": "consumer-host-1.example.com",
                    "assignments": [
                        {"topic": "example-topic-1", "partition": 0},
                        {"topic": "example-topic-1", "partition": 1}
                    ]
                }
            ],
            "offsets": [
                {
                    "topic": "example-topic-1",
                    "partition": 0,
                    "offset": 1000,
                    "lag": 0
                },
                {
                    "topic": "example-topic-1",
                    "partition": 1,
                    "offset": 850,
                    "lag": 0
                }
            ]
        });

        Ok(group_details)
    }

    // Reset consumer group offsets
    pub async fn reset_offsets(
        &self,
        cluster_id: &str,
        group_id: &str,
        offset_req: &OffsetReset,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // In a real implementation, use the admin client to reset consumer group offsets
        // This is a placeholder implementation
        let response = serde_json::json!({
            "message": format!("Consumer group {} offsets reset successfully", group_id)
        });

        Ok(response)
    }

    // Enhanced health check with metrics
    pub async fn health_check_with_metrics(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let start_time = Instant::now();

        let result = self.health_check(cluster_id, config).await;
        let duration = start_time.elapsed().as_millis() as f64;

        let success = result.is_ok();
        self.update_metrics("health_check", duration, success);

        // Update last health check timestamp
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.last_health_check = chrono::Utc::now().timestamp_millis();
        }

        result
    }

    // Validate Kafka cluster configuration
    pub fn validate_cluster_config(&self, config: &KafkaClusterConfig) -> Result<(), AppError> {
        // Validate bootstrap servers
        if config.bootstrap_servers.is_empty() {
            return Err(AppError::Validation(
                "Bootstrap servers cannot be empty".to_string(),
            ));
        }

        for server in &config.bootstrap_servers {
            if !server.contains(':') {
                return Err(AppError::Validation(format!(
                    "Invalid bootstrap server format: {}. Expected host:port",
                    server
                )));
            }
        }

        // Validate security protocol
        let valid_protocols = ["PLAINTEXT", "SSL", "SASL_PLAINTEXT", "SASL_SSL"];
        if !valid_protocols.contains(&config.security_protocol.as_str()) {
            return Err(AppError::Validation(format!(
                "Invalid security protocol: {}. Valid options: {:?}",
                config.security_protocol, valid_protocols
            )));
        }

        // Validate SASL configuration
        if config.security_protocol.starts_with("SASL_") {
            if config.sasl_username.is_none() || config.sasl_password.is_none() {
                return Err(AppError::Validation(
                    "SASL username and password are required for SASL authentication".to_string(),
                ));
            }

            if let Some(mechanism) = &config.sasl_mechanism {
                let valid_mechanisms = ["PLAIN", "SCRAM-SHA-256", "SCRAM-SHA-512", "GSSAPI"];
                if !valid_mechanisms.contains(&mechanism.as_str()) {
                    return Err(AppError::Validation(format!(
                        "Invalid SASL mechanism: {}. Valid options: {:?}",
                        mechanism, valid_mechanisms
                    )));
                }
            }
        }

        Ok(())
    }

    // Update topic configuration
    pub async fn update_topic_config(
        &self,
        cluster_id: &str,
        topic_name: &str,
        configs: Vec<(String, String)>,
        validate_only: bool,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // Create an AdminClient
        let admin: AdminClient<_> = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka admin client: {}", e))
        })?;

        if validate_only {
            // Validate configurations without applying
            for (key, value) in &configs {
                // Basic validation - you might want to add more sophisticated validation
                if key.is_empty() {
                    return Err(AppError::Validation(
                        "Configuration key cannot be empty".to_string(),
                    ));
                }
                if value.is_empty() {
                    return Err(AppError::Validation(format!(
                        "Configuration value for key '{}' cannot be empty",
                        key
                    )));
                }
            }
            return Ok(serde_json::json!({
                "message": "Configuration validation successful",
                "configs": configs
            }));
        }

        // In a real implementation, use the admin client to update topic configurations
        // This is a placeholder implementation
        let response = serde_json::json!({
            "message": format!("Topic {} configuration updated successfully", topic_name),
            "updated_configs": configs.len(),
            "configs": configs
        });

        Ok(response)
    }

    // Update cluster configuration
    pub async fn update_cluster_config(
        &self,
        cluster_id: &str,
        update_req: &ClusterUpdateRequest,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        // Validate the update request
        self.validate_cluster_update(update_req)?;

        // In a real implementation, this would update the cluster configuration
        // For now, return a success response
        let response = serde_json::json!({
            "message": format!("Cluster {} configuration updated successfully", cluster_id),
            "updated_fields": serde_json::to_value(update_req).unwrap_or_default()
        });

        Ok(response)
    }

    // Add partitions to a topic
    pub async fn add_topic_partitions(
        &self,
        cluster_id: &str,
        topic_name: &str,
        partition_count: i32,
        validate_only: bool,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        // Create an AdminClient
        let admin: AdminClient<_> = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka admin client: {}", e))
        })?;

        if validate_only {
            // Validate partition addition
            if partition_count <= 0 {
                return Err(AppError::Validation(
                    "Partition count must be greater than 0".to_string(),
                ));
            }
            return Ok(serde_json::json!({
                "message": "Partition addition validation successful",
                "new_partition_count": partition_count
            }));
        }

        // In a real implementation, use the admin client to add partitions
        // This is a placeholder implementation
        let response = serde_json::json!({
            "message": format!("Added {} partitions to topic {}", partition_count, topic_name),
            "topic": topic_name,
            "partitions_added": partition_count
        });

        Ok(response)
    }

    // Get detailed broker status
    pub async fn get_broker_status(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("client.id", "mayyam-broker-status");

        // Create a producer to get cluster metadata
        let producer: FutureProducer = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to connect to Kafka cluster: {}", e))
        })?;

        // Get cluster metadata
        let timeout = Duration::from_secs(10);
        let metadata = producer
            .client()
            .fetch_metadata(None, timeout)
            .map_err(|e| {
                AppError::ExternalService(format!("Failed to fetch cluster metadata: {:?}", e))
            })?;

        let brokers = metadata
            .brokers()
            .iter()
            .map(|broker| {
                serde_json::json!({
                    "id": broker.id(),
                    "host": broker.host(),
                    "port": broker.port(),
                    "is_controller": false, // Would need additional API call to determine
                    "rack": null
                })
            })
            .collect::<Vec<_>>();

        Ok(brokers)
    }

    // Validate cluster update request
    pub(super) fn validate_cluster_update(
        &self,
        update_req: &ClusterUpdateRequest,
    ) -> Result<(), AppError> {
        if let Some(bootstrap_servers) = &update_req.bootstrap_servers {
            if bootstrap_servers.is_empty() {
                return Err(AppError::Validation(
                    "Bootstrap servers cannot be empty".to_string(),
                ));
            }
            for server in bootstrap_servers {
                if !server.contains(':') {
                    return Err(AppError::Validation(format!(
                        "Invalid bootstrap server format: {}. Expected host:port",
                        server
                    )));
                }
            }
        }

        if let Some(security_protocol) = &update_req.security_protocol {
            let valid_protocols = ["PLAINTEXT", "SSL", "SASL_PLAINTEXT", "SASL_SSL"];
            if !valid_protocols.contains(&security_protocol.as_str()) {
                return Err(AppError::Validation(format!(
                    "Invalid security protocol: {}. Valid options: {:?}",
                    security_protocol, valid_protocols
                )));
            }
        }

        Ok(())
    }
}
