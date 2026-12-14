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

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KafkaClusterConfig {
    pub name: String,
    pub bootstrap_servers: Vec<String>,
    pub sasl_username: Option<String>,
    pub sasl_password: Option<String>,
    pub sasl_mechanism: Option<String>,
    pub security_protocol: String,
}

pub mod acl_inventory;
pub mod admin_api_inventory;
pub mod backup_inventory;
pub mod broker_disk_inventory;
pub mod broker_inventory;
pub mod cluster_inventory;
pub mod compaction_policy_inventory;
pub mod connect_inventory;
pub mod connector_inventory;
pub mod consumer_group_inventory;
pub mod consumer_inventory;
pub mod controller_quorum_inventory;
pub mod dead_letter_topic_inventory;
pub mod isr_health_inventory;
pub mod kraft_inventory;
pub mod lag_inventory;
pub mod managed_service_inventory;
pub mod message_replay_inventory;
pub mod mirror_maker_inventory;
pub mod network_throughput_inventory;
pub mod offset_inventory;
pub mod partition_inventory;
pub mod poison_message_inventory;
pub mod producer_inventory;
pub mod quota_inventory;
pub mod replica_inventory;
pub mod restore_inventory;
pub mod retention_policy_inventory;
pub mod sasl_inventory;
pub mod schema_registry_inventory;
pub mod streams_inventory;
pub mod tiered_storage_inventory;
pub mod tls_inventory;
pub mod topic_inventory;
pub mod topic_migration_inventory;
pub mod zookeeper_migration_inventory;
