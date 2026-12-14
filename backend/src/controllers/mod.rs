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

pub mod ai;
pub mod ai_analysis;
pub mod aurora_cluster;
pub mod auth;
pub mod authz;
pub mod aws_account;
pub mod aws_analytics;
pub mod aws_inventory;
pub mod budget;
pub mod chaos;
pub mod cloud;
pub mod cloud_alerts;
pub mod configmaps;
pub mod cost_alerts;
pub mod cost_analytics;
pub mod crds;
pub mod cronjobs;
pub mod data_source;
pub mod database;
pub mod database_inventory;
pub mod database_alerts;
pub mod endpoints;
pub mod explain_plan;
pub mod hpa;
pub mod ingress;
pub mod jobs;
pub mod kafka;
pub mod kubernetes;
pub mod kubernetes_cluster_management;
pub mod limit_ranges;
pub mod llm_analytics;
pub mod llm_model;
pub mod llm_provider;
pub mod mysql_performance;
pub mod network_policies;
pub mod node_ops;
pub mod pdb;
pub mod prompt_template;
pub mod query_fingerprint;
pub mod query_template;
pub mod rbac;
pub mod replica_sets;
pub mod resource_quotas;
pub mod secrets;
pub mod service_accounts;
pub mod slow_query;
pub mod storage_classes;
pub mod sync_run;
pub mod table_analytics;
pub mod unified_llm;
