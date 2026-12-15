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

mod metadata;

impl From<metadata::ReadError> for AppError {
    fn from(err: metadata::ReadError) -> Self {
        match err {
            metadata::ReadError::Missing => AppError::NotFound("Kafka resource not found".into()),
            metadata::ReadError::Busy => {
                AppError::ExternalService("Kafka metadata reader busy".into())
            }
            metadata::ReadError::Broker => {
                AppError::ExternalService("Kafka metadata unavailable".into())
            }
        }
    }
}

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

        let metadata = metadata::cluster(client_config).await?;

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

        let metadata = metadata::cluster(client_config).await?;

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

        match results.as_slice() {
            [Ok(name)] if name == &topic.name => {}
            [Err((_, rdkafka::types::RDKafkaErrorCode::TopicAlreadyExists))] => {
                return Err(AppError::Conflict("Kafka topic already exists".into()))
            }
            _ => {
                return Err(AppError::ExternalService(
                    "Kafka did not confirm topic creation".into(),
                ))
            }
        }

        let response = serde_json::json!({
            "name": topic.name,
            "partitions": partitions,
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

        Ok(metadata::topic_details(client_config, topic_name.into()).await?)
    }

    // Delete a topic
    pub async fn delete_topic(
        &self,
        _cluster_id: &str,
        _topic_name: &str,
        _config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        Err(AppError::NotImplemented(
            "Topic deletion is unavailable".into(),
        ))
    }

    // List consumer groups
    pub async fn list_consumer_groups(
        &self,
        cluster_id: &str,
        config: &crate::config::Config,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let client_config = self.build_client_config(&cluster);

        Ok(metadata::groups(client_config, None).await?)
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

        metadata::groups(client_config, Some(group_id.into()))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::NotFound("Consumer group not found".into()))
    }

    // Reset consumer group offsets
    pub async fn reset_offsets(
        &self,
        _cluster_id: &str,
        _group_id: &str,
        _offset_req: &OffsetReset,
        _config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        Err(AppError::NotImplemented(
            "Consumer offset reset is unavailable".into(),
        ))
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
        _topic_name: &str,
        configs: Vec<(String, String)>,
        validate_only: bool,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        self.get_cluster(cluster_id, config).await?;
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
                "message": "Local configuration syntax validated",
                "applied": false
            }));
        }

        Err(AppError::NotImplemented(
            "Topic configuration changes are unavailable".into(),
        ))
    }

    // Update cluster configuration
    pub async fn update_cluster_config(
        &self,
        _cluster_id: &str,
        update_req: &ClusterUpdateRequest,
        _config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        // Validate the update request
        self.validate_cluster_update(update_req)?;

        Err(AppError::NotImplemented(
            "Cluster configuration changes are unavailable".into(),
        ))
    }

    // Add partitions to a topic
    pub async fn add_topic_partitions(
        &self,
        cluster_id: &str,
        _topic_name: &str,
        partition_count: i32,
        validate_only: bool,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        self.get_cluster(cluster_id, config).await?;
        if validate_only {
            // Validate partition addition
            if partition_count <= 0 {
                return Err(AppError::Validation(
                    "Partition count must be greater than 0".to_string(),
                ));
            }
            return Ok(serde_json::json!({
                "message": "Local partition count validated",
                "applied": false,
                "new_partition_count": partition_count
            }));
        }

        Err(AppError::NotImplemented(
            "Partition changes are unavailable".into(),
        ))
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

        let metadata = metadata::cluster(client_config).await?;

        let brokers = metadata
            .brokers()
            .iter()
            .map(|broker| {
                serde_json::json!({
                    "id": broker.id(),
                    "host": broker.host(),
                    "port": broker.port(),
                    "is_controller": null,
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
