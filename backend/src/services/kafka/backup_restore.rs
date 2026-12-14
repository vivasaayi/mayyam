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
    // ===== BACKUP AND RESTORE CAPABILITIES =====

    /// Backup messages from a topic to storage
    pub async fn backup_topic_messages(
        &self,
        cluster_id: &str,
        request: &MessageBackupRequest,
        config: &crate::config::Config,
    ) -> Result<MessageBackupResponse, AppError> {
        let cluster_config = self.get_cluster(cluster_id, config).await?;

        let mut client_config = self.build_client_config(&cluster_config);
        client_config.set("group.id", &format!("mayyam-backup-{}", request.topic));
        client_config.set("client.id", "mayyam-backup-consumer");
        client_config.set("enable.auto.commit", "false");
        client_config.set("auto.offset.reset", "earliest");
        let consumer: StreamConsumer = client_config
            .create()
            .map_err(|e| AppError::Kafka(format!("Failed to create consumer: {}", e)))?;

        let backup_id = format!(
            "backup_{}_{}",
            request.topic,
            chrono::Utc::now().timestamp()
        );
        let mut total_messages = 0u64;
        let start_time = chrono::Utc::now();
        let start_time_str = start_time.to_rfc3339();

        // Initialize filesystem storage
        let storage_path = PathBuf::from("./backups"); // TODO: Make configurable
        let storage = FileSystemStorage::new(storage_path);
        let compression = CompressionType::Gzip; // TODO: Make configurable

        // Get topic metadata to determine partitions
        let metadata = consumer
            .fetch_metadata(Some(&request.topic), Duration::from_secs(30))
            .map_err(|e| AppError::Kafka(format!("Failed to fetch topic metadata: {}", e)))?;

        let topic_metadata = metadata
            .topics()
            .iter()
            .find(|t| t.name() == request.topic)
            .ok_or_else(|| AppError::NotFound(format!("Topic {} not found", request.topic)))?;

        let partitions_to_backup = request
            .partitions
            .clone()
            .unwrap_or_else(|| (0..topic_metadata.partitions().len() as i32).collect::<Vec<_>>());

        // Assign the specific partitions to the consumer
        let mut tpl = TopicPartitionList::new();
        for &partition in &partitions_to_backup {
            tpl.add_partition(&request.topic, partition);
        }
        consumer
            .assign(&tpl)
            .map_err(|e| AppError::Kafka(format!("Failed to assign partitions: {}", e)))?;

        info!(
            "Backing up {} partitions for topic {}",
            partitions_to_backup.len(),
            request.topic
        );

        // Seek each partition to the starting offset
        for &partition in &partitions_to_backup {
            let timeout = Duration::from_secs(5);
            let seek_offset = match request.start_offset {
                Some(offset) => Offset::Offset(offset),
                None => Offset::Beginning,
            };
            info!("Seeking partition {} to {:?}", partition, seek_offset);
            if let Err(e) = consumer.seek(&request.topic, partition, seek_offset, timeout) {
                warn!("Failed to seek partition {} to offset: {}", partition, e);
            }
        }

        // Map to store messages per partition
        let mut partition_messages_map: HashMap<i32, Vec<BackupMessage>> = HashMap::new();
        for &p in &partitions_to_backup {
            partition_messages_map.insert(p, Vec::new());
        }

        let max_messages = request.max_messages.unwrap_or(u64::MAX);
        let silence_timeout = Duration::from_secs(5);

        info!(
            "Starting consumption loop with silence timeout {:?}",
            silence_timeout
        );

        // Consume all messages until silence timeout or limit reached
        while total_messages < max_messages {
            match tokio::time::timeout(silence_timeout, consumer.recv()).await {
                Ok(Ok(msg)) => {
                    let partition = msg.partition();
                    info!(
                        "Received message from partition {} at offset {}",
                        partition,
                        msg.offset()
                    );
                    if !partitions_to_backup.contains(&partition) {
                        info!("Skipping message from unrequested partition {}", partition);
                        continue;
                    }

                    // Check if we've reached the end offset for this partition
                    if let Some(end_offset) = request.end_offset {
                        if msg.offset() >= end_offset {
                            continue;
                        }
                    }

                    // Extract message data
                    let key = msg.key().map(|k| String::from_utf8_lossy(k).to_string());
                    let value = String::from_utf8_lossy(msg.payload().unwrap_or(&[])).to_string();

                    // Extract headers
                    let headers = if request.include_headers.unwrap_or(true) {
                        msg.headers().map(|hdrs| {
                            (0..hdrs.count())
                                .filter_map(|i| Some(hdrs.get(i)))
                                .map(|h| {
                                    (
                                        h.key.to_string(),
                                        h.value
                                            .map(|v| String::from_utf8_lossy(v).to_string())
                                            .unwrap_or_default(),
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                    } else {
                        None
                    };

                    let backup_message = BackupMessage {
                        offset: msg.offset(),
                        timestamp: msg.timestamp().to_millis().unwrap_or(0),
                        key,
                        value,
                        headers,
                    };

                    if let Some(messages) = partition_messages_map.get_mut(&partition) {
                        messages.push(backup_message);
                        total_messages += 1;
                    }
                }
                Ok(Err(e)) => {
                    warn!("Kafka error during backup: {}", e);
                    break;
                }
                Err(_) => {
                    // Silence timeout
                    break;
                }
            }
        }

        // Store messages for each partition
        for (partition, messages) in partition_messages_map {
            if messages.is_empty() {
                continue;
            }

            let backup_data = BackupData {
                backup_id: backup_id.clone(),
                topic: request.topic.clone(),
                partition,
                messages,
                checksum: 0,
                created_at: start_time_str.clone(),
            };

            storage
                .store_backup(&backup_data, &compression)
                .await
                .map_err(|e| {
                    AppError::Internal(format!(
                        "Failed to store backup for partition {}: {}",
                        partition, e
                    ))
                })?;
        }

        let end_time = chrono::Utc::now();
        let end_time_str = end_time.to_rfc3339();

        // Update metrics
        let duration_ms = (end_time.timestamp_millis() - start_time.timestamp_millis()) as f64;
        self.update_metrics("backup", duration_ms, true);
        self.update_backup_metrics(total_messages, 0); // TODO: Calculate actual data size

        Ok(MessageBackupResponse {
            topic: request.topic.clone(),
            partitions_backed_up: partitions_to_backup,
            total_messages,
            start_time: start_time_str,
            end_time: end_time_str,
            backup_id,
        })
    }

    /// Restore messages from backup to a topic
    pub async fn restore_topic_messages(
        &self,
        cluster_id: &str,
        request: &MessageRestoreRequest,
        config: &crate::config::Config,
    ) -> Result<MessageRestoreResponse, AppError> {
        let cluster_config = self.get_cluster(cluster_id, config).await?;

        let client_config = self.build_client_config(&cluster_config);
        let producer: FutureProducer = client_config
            .create()
            .map_err(|e| AppError::Kafka(format!("Failed to create producer: {}", e)))?;

        let start_time = chrono::Utc::now();
        let start_time_str = start_time.to_rfc3339();
        let mut messages_restored = 0u64;

        // Initialize filesystem storage
        let storage_path = PathBuf::from("./backups"); // TODO: Make configurable
        let storage = FileSystemStorage::new(storage_path);

        // Get backup metadata to determine partitions
        let metadata_path = storage.get_metadata_path(&request.backup_id);
        if !metadata_path.exists() {
            return Err(AppError::NotFound(format!(
                "Backup {} not found",
                request.backup_id
            )));
        }

        let metadata_json = fs::read(&metadata_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read backup metadata: {}", e)))?;
        let metadata: BackupMetadata = serde_json::from_slice(&metadata_json).map_err(|e| {
            AppError::Internal(format!("Failed to deserialize backup metadata: {}", e))
        })?;

        let partitions_to_restore = request
            .partitions
            .clone()
            .unwrap_or_else(|| metadata.partitions.clone());

        // Restore messages from each partition
        for &partition in &partitions_to_restore {
            if !metadata.partitions.contains(&partition) {
                warn!(
                    "Partition {} not found in backup {}, skipping",
                    partition, request.backup_id
                );
                continue;
            }

            // Load backup data for this partition
            let backup_data = storage
                .load_backup(&request.backup_id, partition)
                .await
                .map_err(|e| {
                    AppError::Internal(format!(
                        "Failed to load backup data for partition {}: {}",
                        partition, e
                    ))
                })?;

            // Restore messages to target topic
            for message in &backup_data.messages {
                let mut record = FutureRecord::to(&request.target_topic).payload(&message.value);

                // Add key if present and requested
                if request.preserve_keys.unwrap_or(true) {
                    if let Some(ref key) = message.key {
                        record = record.key(key.as_bytes());
                    }
                }

                // Add headers if present and requested
                if request.preserve_headers.unwrap_or(true) {
                    if let Some(ref headers) = message.headers {
                        let mut owned_headers = OwnedHeaders::new();
                        for (header_key, header_value) in headers {
                            owned_headers = owned_headers.insert(Header {
                                key: header_key.as_str(),
                                value: Some(header_value.as_bytes()),
                            });
                        }
                        record = record.headers(owned_headers);
                    }
                }

                // Send message
                match producer.send(record, Duration::from_secs(10)).await {
                    Ok(_) => {
                        messages_restored += 1;
                    }
                    Err((e, _)) => {
                        warn!("Failed to send message during restore: {}", e);
                        // Continue with other messages
                    }
                }
            }
        }

        let end_time = chrono::Utc::now();
        let end_time_str = end_time.to_rfc3339();

        // Update metrics
        let duration_ms = (end_time.timestamp_millis() - start_time.timestamp_millis()) as f64;
        self.update_metrics("restore", duration_ms, true);
        self.update_restore_metrics(messages_restored, 0); // TODO: Calculate actual data size

        Ok(MessageRestoreResponse {
            target_topic: request.target_topic.clone(),
            messages_restored,
            partitions_restored: partitions_to_restore,
            start_time: start_time_str,
            end_time: end_time_str,
        })
    }
}
