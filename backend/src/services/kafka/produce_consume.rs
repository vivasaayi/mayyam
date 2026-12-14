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
    // Produce a message to a topic
    #[tracing::instrument(skip(self, message, config), fields(cluster_id = %cluster_id, topic_name = %topic_name))]
    pub async fn produce_message(
        &self,
        cluster_id: &str,
        topic_name: &str,
        message: &KafkaMessage,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("client.id", "mayyam-producer");

        // Create a producer
        let producer: FutureProducer = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka producer: {}", e))
        })?;

        // Build headers if present
        let headers = if let Some(hdrs) = &message.headers {
            let mut owned_headers = OwnedHeaders::new();
            for (key, value) in hdrs {
                owned_headers = owned_headers.insert(Header {
                    key,
                    value: Some(value.as_bytes()),
                });
            }
            Some(owned_headers)
        } else {
            None
        };

        // Create the record
        let mut record = FutureRecord::to(topic_name).payload(&message.value);

        if let Some(ref key) = message.key {
            record = record.key(key.as_bytes());
        }

        if let Some(h) = headers {
            record = record.headers(h);
        }

        // Send the message with timeout
        let delivery_status = producer
            .send(record, Duration::from_secs(10))
            .await
            .map_err(|e| {
                KAFKA_OPERATION_ERRORS
                    .with_label_values(&[cluster_id, "produce"])
                    .inc();
                AppError::ExternalService(format!("Failed to send message: {:?}", e))
            })?;

        KAFKA_MESSAGES_PRODUCED
            .with_label_values(&[cluster_id, topic_name])
            .inc();

        let response = serde_json::json!({
            "message": "Message produced successfully",
            "offset": delivery_status.0,
            "partition": delivery_status.1,
            "timestamp": chrono::Utc::now().timestamp_millis()
        });

        Ok(response)
    }

    // Consume messages from a topic
    #[tracing::instrument(skip(self, options, config), fields(cluster_id = %cluster_id, topic_name = %topic_name))]
    pub async fn consume_messages(
        &self,
        cluster_id: &str,
        topic_name: &str,
        options: &ConsumeOptions,
        config: &crate::config::Config,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("group.id", &options.group_id);
        client_config.set("client.id", "mayyam-consumer");
        client_config.set("enable.auto.commit", "false"); // Manual commit for better control

        // Set auto offset reset
        if options.from_beginning.unwrap_or(false) {
            client_config.set("auto.offset.reset", "earliest");
        } else {
            client_config.set("auto.offset.reset", "latest");
        }

        // Create a consumer
        let consumer: StreamConsumer = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka consumer: {}", e))
        })?;

        // Subscribe to the topic
        consumer.subscribe(&[topic_name]).map_err(|e| {
            AppError::ExternalService(format!("Failed to subscribe to topic: {}", e))
        })?;

        let max_messages = options.max_messages.unwrap_or(10);
        let timeout_ms = options.timeout_ms.unwrap_or(5000);
        let mut messages = Vec::new();

        // Consume messages with timeout
        let timeout_duration = Duration::from_millis(timeout_ms);
        let start_time = std::time::Instant::now();

        while messages.len() < max_messages as usize {
            let elapsed = start_time.elapsed();
            if elapsed >= timeout_duration {
                break;
            }

            let remain = timeout_duration - elapsed;
            match tokio::time::timeout(remain, consumer.recv()).await {
                Ok(Ok(message)) => {
                    let payload = message
                        .payload()
                        .map(|p| String::from_utf8_lossy(p).to_string())
                        .unwrap_or_else(|| "".to_string());

                    let key = message
                        .key()
                        .map(|k| String::from_utf8_lossy(k).to_string());

                    // Extract headers
                    let headers = message
                        .headers()
                        .map(|hdrs| {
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
                        .unwrap_or_default();

                    let msg_json = serde_json::json!({
                        "partition": message.partition(),
                        "offset": message.offset(),
                        "timestamp": message.timestamp().to_millis().unwrap_or(0),
                        "key": key,
                        "value": payload,
                        "headers": headers
                    });

                    messages.push(msg_json);
                    KAFKA_MESSAGES_CONSUMED
                        .with_label_values(&[cluster_id, topic_name])
                        .inc();

                    // Manually commit the offset
                    if let Err(e) = consumer.commit_message(&message, CommitMode::Async) {
                        error!("Failed to commit message offset: {:?}", e);
                    }
                }
                Ok(Err(e)) => {
                    KAFKA_OPERATION_ERRORS
                        .with_label_values(&[cluster_id, "consume"])
                        .inc();
                    error!("Error while consuming message: {:?}", e);
                    break;
                }
                Err(_) => {
                    // Timeout expired
                    break;
                }
            }

            // Check timeout
            if start_time.elapsed() >= timeout_duration {
                break;
            }
        }

        Ok(messages)
    }

    // Batch message production for better throughput
    pub async fn produce_batch(
        &self,
        cluster_id: &str,
        topic_name: &str,
        messages: Vec<KafkaMessage>,
        config: &crate::config::Config,
    ) -> Result<serde_json::Value, AppError> {
        let start_time = Instant::now();
        let cluster = self.get_cluster(cluster_id, config).await?;
        let mut client_config = self.build_client_config(&cluster);
        client_config.set("client.id", "mayyam-batch-producer");

        let producer: FutureProducer = client_config.create().map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kafka producer: {}", e))
        })?;

        let mut send_futures = Vec::new();
        let mut total_size = 0;

        for message in messages {
            total_size += message.value.len();

            // Prepare data for this individual message
            let topic_name = topic_name.to_string();
            let value_data = message.value.into_bytes();
            let key_data = message.key.map(|k| k.into_bytes());
            let headers_data = message.headers;

            // Clone the producer for this message
            let producer_clone = producer.clone();

            // Create an async future that owns all the data it needs
            let send_future = async move {
                // Create the record inside the async block with owned data
                let mut record = FutureRecord::to(&topic_name).payload(&value_data);

                if let Some(ref key_bytes) = key_data {
                    record = record.key(key_bytes);
                }

                if let Some(headers) = headers_data {
                    let mut owned_headers = OwnedHeaders::new();
                    for (header_key, header_value) in headers {
                        owned_headers = owned_headers.insert(Header {
                            key: header_key.as_str(),
                            value: Some(header_value.as_bytes()),
                        });
                    }
                    record = record.headers(owned_headers);
                }

                producer_clone.send(record, Duration::from_secs(10)).await
            };

            send_futures.push(send_future);
        }

        // Rename to match the rest of the function
        let futures = send_futures;

        // Wait for all messages to be sent
        let mut results = Vec::new();
        for future in futures {
            match future.await {
                Ok((partition, offset)) => {
                    results.push(serde_json::json!({
                        "partition": partition,
                        "offset": offset,
                        "status": "success"
                    }));
                }
                Err(e) => {
                    warn!("Failed to send message in batch: {:?}", e);
                    results.push(serde_json::json!({
                        "status": "error",
                        "error": format!("{:?}", e)
                    }));
                }
            }
        }

        let duration = start_time.elapsed().as_millis() as f64;
        self.update_metrics("batch_produce", duration, true);

        // Update message count
        if let Ok(mut metrics) = self.metrics.lock() {
            metrics.messages_produced += results.len() as u64;
        }

        Ok(serde_json::json!({
            "message": "Batch production completed",
            "total_messages": results.len(),
            "total_size_bytes": total_size,
            "duration_ms": duration,
            "results": results
        }))
    }

    // Produce message with retry logic
    pub async fn produce_with_retry(
        &self,
        cluster_id: &str,
        topic_name: &str,
        message: &KafkaMessage,
        config: &crate::config::Config,
        max_retries: u32,
    ) -> Result<serde_json::Value, AppError> {
        let mut last_error = None;

        for attempt in 0..=max_retries {
            let start_time = Instant::now();

            match self
                .produce_message(cluster_id, topic_name, message, config)
                .await
            {
                Ok(result) => {
                    let duration = start_time.elapsed().as_millis() as f64;
                    self.update_metrics("produce_with_retry", duration, true);
                    return Ok(result);
                }
                Err(e) => {
                    last_error = Some(e);
                    if attempt < max_retries {
                        let delay = Duration::from_millis(100 * (2_u64.pow(attempt)));
                        warn!("Attempt {} failed, retrying in {:?}", attempt + 1, delay);
                        tokio::time::sleep(delay).await;
                    }
                }
            }
        }

        let error = last_error.unwrap_or_else(|| AppError::Internal("Unknown error".to_string()));
        self.update_metrics("produce_with_retry", 0.0, false);
        Err(error)
    }
}
