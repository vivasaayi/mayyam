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

// filepath: /Users/rajanpanneerselvam/work/mayyam/backend/src/services/kubernetes/daemon_sets/mod.rs
use chrono::Utc;
use k8s_openapi::api::apps::v1::DaemonSet;
use k8s_openapi::api::core::v1::Pod;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelector;
use kube::api::{DeleteParams, ListParams, Patch, PatchParams};
use kube::config::{Config as KubeConfig, KubeConfigOptions, Kubeconfig};
use kube::{Api, Client, ResourceExt};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

use crate::errors::AppError;
use crate::models::cluster::KubernetesClusterConfig;
use crate::services::kubernetes::daemon_set_inventory::{
    DaemonSetContainerInventoryItem, DaemonSetInventoryItem,
};
// Use the PodInfo and convert_kube_pod_to_pod_info from the pods module
use crate::services::kubernetes::pod::{convert_kube_pod_to_pod_info, PodInfo};

#[derive(Debug, Serialize, Deserialize)]
pub struct DaemonSetInfo {
    pub name: String,
    pub namespace: String,
    pub desired_number_scheduled: i32,
    pub current_number_scheduled: i32,
    pub number_ready: i32,
    pub number_available: i32,
    pub number_misscheduled: i32,
    pub age: String,
    pub images: Vec<String>,
}

pub struct DaemonSetsService;

fn convert_kube_daemonset_to_daemonset_inventory(
    daemonset: &DaemonSet,
    cluster_id: &str,
    current_namespace: &str,
    collected_at: chrono::DateTime<Utc>,
) -> DaemonSetInventoryItem {
    let namespace = daemonset
        .namespace()
        .unwrap_or_else(|| current_namespace.to_string());
    let spec = daemonset.spec.as_ref();
    let status = daemonset.status.as_ref();
    let pod_spec = spec.and_then(|spec| spec.template.spec.as_ref());
    let containers = pod_spec
        .map(|pod_spec| {
            pod_spec
                .containers
                .iter()
                .map(|container| DaemonSetContainerInventoryItem {
                    name: container.name.clone(),
                    image: container.image.clone(),
                    privileged: container
                        .security_context
                        .as_ref()
                        .and_then(|security_context| security_context.privileged),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    DaemonSetInventoryItem {
        cluster_id: cluster_id.to_string(),
        namespace,
        name: daemonset.name_any(),
        desired_number_scheduled: status.map_or(0, |status| status.desired_number_scheduled),
        current_number_scheduled: status.map_or(0, |status| status.current_number_scheduled),
        number_ready: status.map_or(0, |status| status.number_ready),
        number_available: status
            .and_then(|status| status.number_available)
            .unwrap_or(0),
        number_unavailable: status
            .and_then(|status| status.number_unavailable)
            .unwrap_or(0),
        number_misscheduled: status.map_or(0, |status| status.number_misscheduled),
        updated_number_scheduled: status
            .and_then(|status| status.updated_number_scheduled)
            .unwrap_or(0),
        generation: daemonset.metadata.generation,
        observed_generation: status.and_then(|status| status.observed_generation),
        labels: daemonset.metadata.labels.clone().unwrap_or_default(),
        annotations: daemonset.metadata.annotations.clone().unwrap_or_default(),
        selector: spec
            .and_then(|spec| spec.selector.match_labels.clone())
            .unwrap_or_default(),
        pod_template_labels: spec
            .and_then(|spec| {
                spec.template
                    .metadata
                    .as_ref()
                    .and_then(|metadata| metadata.labels.clone())
            })
            .unwrap_or_default(),
        containers,
        update_strategy_type: spec.and_then(|spec| {
            spec.update_strategy
                .as_ref()
                .and_then(|strategy| strategy.type_.clone())
        }),
        service_account_name: pod_spec.and_then(|pod_spec| pod_spec.service_account_name.clone()),
        host_network: pod_spec
            .and_then(|pod_spec| pod_spec.host_network)
            .unwrap_or(false),
        created_at: daemonset
            .metadata
            .creation_timestamp
            .as_ref()
            .map(|timestamp| crate::services::kubernetes::utc_time(timestamp.0)),
        collected_at,
    }
}

fn label_selector_to_string(selector: &LabelSelector) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(match_labels) = &selector.match_labels {
        for (key, value) in match_labels {
            parts.push(format!("{}={}", key, value));
        }
    }
    if let Some(match_expressions) = &selector.match_expressions {
        for expr in match_expressions {
            let key = &expr.key;
            let op = expr.operator.as_str();
            match op {
                "In" => {
                    if let Some(values) = &expr.values {
                        parts.push(format!("{} in ({})", key, values.join(",")));
                    }
                }
                "NotIn" => {
                    if let Some(values) = &expr.values {
                        parts.push(format!("{} notin ({})", key, values.join(",")));
                    }
                }
                "Exists" => parts.push(key.to_string()),
                "DoesNotExist" => parts.push(format!("!{}", key)),
                _ => {} // Unknown operator, or let Kubernetes handle malformed selectors
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(","))
    }
}

impl DaemonSetsService {
    pub fn new() -> Self {
        DaemonSetsService {}
    }

    async fn get_kube_client(cluster_config: &KubernetesClusterConfig) -> Result<Client, AppError> {
        let kubeconfig = if let Some(path) = &cluster_config.kube_config_path {
            Kubeconfig::read_from(path).map_err(|e| {
                AppError::ExternalService(format!("Failed to read kubeconfig from path: {}", e))
            })?
        } else {
            let infer_config = kube::Config::infer().await.map_err(|e| {
                AppError::ExternalService(format!("Failed to infer Kubernetes config: {}", e))
            })?;
            return Client::try_from(infer_config).map_err(|e| {
                AppError::ExternalService(format!(
                    "Failed to create Kubernetes client from inferred config: {}",
                    e
                ))
            });
        };

        let client_config = KubeConfig::from_custom_kubeconfig(
            kubeconfig,
            &KubeConfigOptions {
                context: cluster_config.kube_context.clone(),
                cluster: None,
                user: None,
            },
        )
        .await
        .map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kubernetes client config: {}", e))
        })?;

        Client::try_from(client_config).map_err(|e| {
            AppError::ExternalService(format!("Failed to create Kubernetes client: {}", e))
        })
    }

    pub async fn list_daemon_sets(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
    ) -> Result<Vec<DaemonSetInfo>, AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let api: Api<DaemonSet> = Api::namespaced(client, namespace);
        let lp = ListParams::default();
        let ds_list = api.list(&lp).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to list daemon sets in namespace \'{}\': {}",
                namespace, e
            ))
        })?;

        let mut infos = Vec::new();
        for ds in ds_list {
            let name = ds.name_any();
            let status = ds.status.as_ref();
            let spec = ds.spec.as_ref();

            let age = ds.metadata.creation_timestamp.as_ref().map_or_else(
                || "Unknown".to_string(),
                |ts| {
                    let creation_time = crate::services::kubernetes::utc_time(ts.0);
                    let duration = Utc::now().signed_duration_since(creation_time);
                    if duration.num_days() > 0 {
                        format!("{}d", duration.num_days())
                    } else if duration.num_hours() > 0 {
                        format!("{}h", duration.num_hours())
                    } else if duration.num_minutes() > 0 {
                        format!("{}m", duration.num_minutes())
                    } else {
                        format!("{}s", duration.num_seconds())
                    }
                },
            );

            let images = spec
                .and_then(|s| s.template.spec.as_ref())
                .map(|pod_spec| {
                    pod_spec
                        .containers
                        .iter()
                        .filter_map(|c| c.image.clone())
                        .collect::<Vec<String>>()
                })
                .unwrap_or_default();

            infos.push(DaemonSetInfo {
                name,
                namespace: namespace.to_string(),
                desired_number_scheduled: status.map_or(0, |s| s.desired_number_scheduled),
                current_number_scheduled: status.map_or(0, |s| s.current_number_scheduled),
                number_ready: status.map_or(0, |s| s.number_ready),
                number_available: status.map_or(0, |s| s.number_available.unwrap_or(0)),
                number_misscheduled: status.map_or(0, |s| s.number_misscheduled),
                age,
                images,
            });
        }
        Ok(infos)
    }

    pub async fn list_daemonset_inventory(
        &self,
        cluster_config: &KubernetesClusterConfig,
        cluster_id: &str,
        namespace: Option<&str>,
    ) -> Result<Vec<DaemonSetInventoryItem>, AppError> {
        let namespace = namespace
            .map(str::trim)
            .filter(|namespace| !namespace.is_empty());
        let client = Self::get_kube_client(cluster_config).await?;
        let api: Api<DaemonSet> = match namespace {
            Some(namespace) if namespace != "all" => Api::namespaced(client, namespace),
            _ => Api::all(client),
        };
        let lp = ListParams::default();
        let collected_at = Utc::now();
        let ds_list = api.list(&lp).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to list DaemonSet inventory in namespace '{}': {}",
                namespace.unwrap_or("all"),
                e
            ))
        })?;
        let fallback_namespace = namespace
            .filter(|namespace| *namespace != "all")
            .unwrap_or("");

        Ok(ds_list
            .iter()
            .map(|daemonset| {
                convert_kube_daemonset_to_daemonset_inventory(
                    daemonset,
                    cluster_id,
                    fallback_namespace,
                    collected_at,
                )
            })
            .collect())
    }

    pub async fn get_daemon_set_details(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
        name: &str,
    ) -> Result<DaemonSet, AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let api: Api<DaemonSet> = Api::namespaced(client, namespace);
        api.get(name).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to get daemon set \'{}\' in namespace \'{}\': {}",
                name, namespace, e
            ))
        })
    }

    pub async fn get_pods_for_daemon_set(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
        daemon_set_name: &str,
    ) -> Result<Vec<PodInfo>, AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let daemon_set_api: Api<DaemonSet> = Api::namespaced(client.clone(), namespace);
        let pod_api: Api<Pod> = Api::namespaced(client, namespace);

        let daemon_set = daemon_set_api.get(daemon_set_name).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to get daemon set '{}' in namespace '{}': {}",
                daemon_set_name, namespace, e
            ))
        })?;

        let selector = daemon_set.spec.as_ref().map(|spec| &spec.selector);
        let label_selector_str = selector
            .and_then(label_selector_to_string) // Use the existing helper
            .unwrap_or_default();

        if label_selector_str.is_empty() {
            return Ok(vec![]); // No selector means no pods
        }

        let lp = ListParams::default().labels(&label_selector_str);
        let pod_list = pod_api.list(&lp).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to list pods for daemon set '{}' in namespace '{}' using selector '{}': {}",
                daemon_set_name, namespace, label_selector_str, e
            ))
        })?;

        let pod_infos = pod_list
            .iter()
            .map(|pod| convert_kube_pod_to_pod_info(pod, namespace)) // Use shared helper
            .collect();

        Ok(pod_infos)
    }

    pub async fn delete_daemon_set(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
        name: &str,
    ) -> Result<(), AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let api: Api<DaemonSet> = Api::namespaced(client, namespace);
        api.delete(name, &DeleteParams::default())
            .await
            .map_err(|e| {
                AppError::ExternalService(format!(
                    "Failed to delete daemon set \'{}\' in namespace \'{}\': {}",
                    name, namespace, e
                ))
            })?;
        Ok(())
    }

    pub async fn restart_daemon_set(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
        name: &str,
    ) -> Result<(), AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let api: Api<DaemonSet> = Api::namespaced(client, namespace);

        let mut annotations = BTreeMap::new();
        annotations.insert(
            "kubectl.kubernetes.io/restartedAt".to_string(),
            Utc::now().to_rfc3339(),
        );

        let patch = json!({
            "spec": {
                "template": {
                    "metadata": {
                        "annotations": annotations
                    }
                }
            }
        });

        api.patch(name, &PatchParams::default(), &Patch::Merge(&patch))
            .await
            .map_err(|e| {
                AppError::ExternalService(format!(
                    "Failed to restart daemon set \'{}\' in namespace \'{}\': {}",
                    name, namespace, e
                ))
            })?;
        Ok(())
    }

    pub async fn delete_all_pods_for_daemon_set(
        &self,
        cluster_config: &KubernetesClusterConfig,
        namespace: &str,
        daemon_set_name: &str,
    ) -> Result<(), AppError> {
        let client = Self::get_kube_client(cluster_config).await?;
        let ds_api: Api<DaemonSet> = Api::namespaced(client.clone(), namespace);

        let ds = ds_api.get(daemon_set_name).await.map_err(|e| {
            AppError::ExternalService(format!(
                "Failed to get daemon set \'{}\': {}",
                daemon_set_name, e
            ))
        })?;

        let selector_string = ds
            .spec
            .as_ref()
            .map(|spec| spec.selector.clone())
            .and_then(|selector| label_selector_to_string(&selector));

        if let Some(sel) = selector_string {
            let pods_api: Api<Pod> = Api::namespaced(client, namespace);
            let lp = ListParams::default().labels(&sel);
            let pod_list = pods_api.list(&lp).await.map_err(|e| {
                AppError::ExternalService(format!(
                    "Failed to list pods for daemon set \'{}\': {}",
                    daemon_set_name, e
                ))
            })?;

            for pod in pod_list {
                let pod_name = pod.name_any();
                pods_api
                    .delete(&pod_name, &DeleteParams::default())
                    .await
                    .map_err(|e| {
                        AppError::ExternalService(format!(
                            "Failed to delete pod \'{}\' for daemon set \'{}\': {}",
                            pod_name, daemon_set_name, e
                        ))
                    })?;
            }
        }
        // If no selector, or selector doesn't match any pods, this is a no-op for pod deletion.
        Ok(())
    }
}
