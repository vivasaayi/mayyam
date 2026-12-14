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

// ===== FILESYSTEM STORAGE STRUCTURES =====

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupData {
    pub backup_id: String,
    pub topic: String,
    pub partition: i32,
    pub messages: Vec<BackupMessage>,
    pub checksum: u32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMessage {
    pub offset: i64,
    pub timestamp: i64,
    pub key: Option<String>,
    pub value: String,
    pub headers: Option<Vec<(String, String)>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMetadata {
    pub backup_id: String,
    pub topic: String,
    pub partitions: Vec<i32>,
    pub total_messages: u64,
    pub compression_type: CompressionType,
    pub created_at: String,
    pub checksum: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CompressionType {
    None,
    Gzip,
    Snappy,
    Lz4,
}

#[async_trait::async_trait]
pub trait BackupStorage {
    async fn store_backup(
        &self,
        backup_data: &BackupData,
        compression: &CompressionType,
    ) -> Result<(), AppError>;
    async fn load_backup(&self, backup_id: &str, partition: i32) -> Result<BackupData, AppError>;
    async fn list_backups(&self, topic: Option<&str>) -> Result<Vec<BackupMetadata>, AppError>;
    async fn delete_backup(&self, backup_id: &str) -> Result<(), AppError>;
    async fn validate_backup(&self, backup_id: &str) -> Result<bool, AppError>;
}

pub struct FileSystemStorage {
    base_path: PathBuf,
}

impl FileSystemStorage {
    pub fn new(base_path: PathBuf) -> Self {
        Self { base_path }
    }

    fn get_backup_path(
        &self,
        backup_id: &str,
        partition: i32,
        compression: &CompressionType,
    ) -> PathBuf {
        let extension = match compression {
            CompressionType::Gzip => "json.gz",
            CompressionType::Snappy => "json.sz",
            CompressionType::Lz4 => "json.lz4",
            CompressionType::None => "json",
        };
        self.base_path
            .join(backup_id)
            .join(format!("partition_{}.{}", partition, extension))
    }

    pub(super) fn get_metadata_path(&self, backup_id: &str) -> PathBuf {
        self.base_path.join(backup_id).join("metadata.json")
    }

    async fn compress_data(
        &self,
        data: &[u8],
        compression: &CompressionType,
    ) -> Result<Vec<u8>, AppError> {
        match compression {
            CompressionType::None => Ok(data.to_vec()),
            CompressionType::Gzip => {
                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                encoder
                    .write_all(data)
                    .map_err(|e| AppError::Internal(format!("Gzip compression failed: {}", e)))?;
                encoder.finish().map_err(|e| {
                    AppError::Internal(format!("Gzip compression finish failed: {}", e))
                })
            }
            CompressionType::Snappy => {
                let mut encoder = SnapEncoder::new(Vec::new());
                encoder
                    .write_all(data)
                    .map_err(|e| AppError::Internal(format!("Snappy compression failed: {}", e)))?;
                encoder.into_inner().map_err(|e| {
                    AppError::Internal(format!("Snappy compression finish failed: {}", e))
                })
            }
            CompressionType::Lz4 => {
                use lz4::block::{compress, CompressionMode};
                compress(data, Some(CompressionMode::DEFAULT), false)
                    .map_err(|e| AppError::Internal(format!("LZ4 compression failed: {}", e)))
            }
        }
    }

    async fn decompress_data(
        &self,
        data: &[u8],
        compression: &CompressionType,
    ) -> Result<Vec<u8>, AppError> {
        match compression {
            CompressionType::None => Ok(data.to_vec()),
            CompressionType::Gzip => {
                let mut decoder = GzDecoder::new(data);
                let mut decompressed = Vec::new();
                decoder
                    .read_to_end(&mut decompressed)
                    .map_err(|e| AppError::Internal(format!("Gzip decompression failed: {}", e)))?;
                Ok(decompressed)
            }
            CompressionType::Snappy => {
                let mut decoder = SnapDecoder::new(data);
                let mut decompressed = Vec::new();
                decoder.read_to_end(&mut decompressed).map_err(|e| {
                    AppError::Internal(format!("Snappy decompression failed: {}", e))
                })?;
                Ok(decompressed)
            }
            CompressionType::Lz4 => {
                use lz4::block::decompress;
                decompress(data, None)
                    .map_err(|e| AppError::Internal(format!("LZ4 decompression failed: {}", e)))
            }
        }
    }

    fn calculate_checksum(&self, data: &[u8]) -> u32 {
        let mut hasher = Crc32Hasher::new();
        hasher.update(data);
        hasher.finalize()
    }
}

#[async_trait::async_trait]
impl BackupStorage for FileSystemStorage {
    async fn store_backup(
        &self,
        backup_data: &BackupData,
        compression: &CompressionType,
    ) -> Result<(), AppError> {
        // Create backup directory
        let backup_dir = self.base_path.join(&backup_data.backup_id);
        fs::create_dir_all(&backup_dir)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to create backup directory: {}", e)))?;

        // Serialize backup data
        let json_data = serde_json::to_vec(backup_data)
            .map_err(|e| AppError::Internal(format!("Failed to serialize backup data: {}", e)))?;

        // Compress data
        let compressed_data = self.compress_data(&json_data, compression).await?;

        // Write to file
        let file_path =
            self.get_backup_path(&backup_data.backup_id, backup_data.partition, compression);
        fs::write(&file_path, &compressed_data)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to write backup file: {}", e)))?;

        // Create and store metadata
        let metadata = BackupMetadata {
            backup_id: backup_data.backup_id.clone(),
            topic: backup_data.topic.clone(),
            partitions: vec![backup_data.partition],
            total_messages: backup_data.messages.len() as u64,
            compression_type: compression.clone(),
            created_at: backup_data.created_at.clone(),
            checksum: self.calculate_checksum(&json_data),
        };

        let metadata_path = self.get_metadata_path(&backup_data.backup_id);
        let metadata_json = serde_json::to_vec(&metadata)
            .map_err(|e| AppError::Internal(format!("Failed to serialize metadata: {}", e)))?;
        fs::write(&metadata_path, &metadata_json)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to write metadata file: {}", e)))?;

        Ok(())
    }

    async fn load_backup(&self, backup_id: &str, partition: i32) -> Result<BackupData, AppError> {
        // First read metadata to determine compression type
        let metadata_path = self.get_metadata_path(backup_id);
        let metadata_json = fs::read(&metadata_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read metadata file: {}", e)))?;
        let metadata: BackupMetadata = serde_json::from_slice(&metadata_json)
            .map_err(|e| AppError::Internal(format!("Failed to deserialize metadata: {}", e)))?;

        // Read backup data
        let file_path = self.get_backup_path(backup_id, partition, &metadata.compression_type);
        let compressed_data = fs::read(&file_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read backup file: {}", e)))?;

        // Decompress data
        let json_data = self
            .decompress_data(&compressed_data, &metadata.compression_type)
            .await?;

        // Verify checksum
        let calculated_checksum = self.calculate_checksum(&json_data);
        if calculated_checksum != metadata.checksum {
            return Err(AppError::Internal(
                "Backup data checksum verification failed".to_string(),
            ));
        }

        // Deserialize backup data
        let backup_data: BackupData = serde_json::from_slice(&json_data)
            .map_err(|e| AppError::Internal(format!("Failed to deserialize backup data: {}", e)))?;

        Ok(backup_data)
    }

    async fn list_backups(&self, topic: Option<&str>) -> Result<Vec<BackupMetadata>, AppError> {
        let mut backups = Vec::new();

        // Walk through backup directories
        for entry in WalkDir::new(&self.base_path).min_depth(1).max_depth(1) {
            let entry = entry.map_err(|e| {
                AppError::Internal(format!("Failed to read directory entry: {}", e))
            })?;

            if entry.file_type().is_dir() {
                let backup_id = entry.file_name().to_string_lossy().to_string();
                let metadata_path = entry.path().join("metadata.json");

                if metadata_path.exists() {
                    let metadata_json = fs::read(&metadata_path).await.map_err(|e| {
                        AppError::Internal(format!(
                            "Failed to read metadata for backup {}: {}",
                            backup_id, e
                        ))
                    })?;
                    let metadata: BackupMetadata =
                        serde_json::from_slice(&metadata_json).map_err(|e| {
                            AppError::Internal(format!(
                                "Failed to deserialize metadata for backup {}: {}",
                                backup_id, e
                            ))
                        })?;

                    // Filter by topic if specified
                    if topic.is_none() || topic == Some(&metadata.topic) {
                        backups.push(metadata);
                    }
                }
            }
        }

        Ok(backups)
    }

    async fn delete_backup(&self, backup_id: &str) -> Result<(), AppError> {
        let backup_dir = self.base_path.join(backup_id);
        fs::remove_dir_all(&backup_dir)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to delete backup directory: {}", e)))?;
        Ok(())
    }

    async fn validate_backup(&self, backup_id: &str) -> Result<bool, AppError> {
        // Check if metadata exists
        let metadata_path = self.get_metadata_path(backup_id);
        if !metadata_path.exists() {
            return Ok(false);
        }

        // Read and validate metadata
        let metadata_json = fs::read(&metadata_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read metadata: {}", e)))?;
        let metadata: BackupMetadata = serde_json::from_slice(&metadata_json)
            .map_err(|e| AppError::Internal(format!("Failed to deserialize metadata: {}", e)))?;

        // Check if all partition files exist and validate checksums
        for &partition in &metadata.partitions {
            let file_path = self.get_backup_path(backup_id, partition, &metadata.compression_type);
            if !file_path.exists() {
                return Ok(false);
            }

            // Read and validate data
            let compressed_data = fs::read(&file_path)
                .await
                .map_err(|e| AppError::Internal(format!("Failed to read backup file: {}", e)))?;
            let json_data = self
                .decompress_data(&compressed_data, &metadata.compression_type)
                .await?;
            let calculated_checksum = self.calculate_checksum(&json_data);

            if calculated_checksum != metadata.checksum {
                return Ok(false);
            }
        }

        Ok(true)
    }
}
