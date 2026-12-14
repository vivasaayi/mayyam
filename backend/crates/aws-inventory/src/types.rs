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

use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use crate::aws_resource::Model as AwsResourceModel;
pub use mayyam_posture::*;

/// Stale-data failure path shared by every evaluator. `reason_code` is the
/// service-specific stale code (e.g. `EC2_INV_STALE_DATA`).
pub fn check_stale(
    resource: &AwsResourceModel,
    pillar: Pillar,
    reason_code: &str,
    now: DateTime<Utc>,
) -> Option<InventoryFinding> {
    let age_hours = (now - resource.last_refreshed).num_hours();
    if age_hours <= DEFAULT_STALE_AFTER_HOURS {
        return None;
    }
    Some(InventoryFinding {
        resource_id: resource.resource_id.clone(),
        arn: resource.arn.clone(),
        pillar,
        reason_code: reason_code.to_string(),
        severity: Severity::Medium,
        message: format!(
            "Inventory data for {} is {} hours old (threshold {} hours); pillar evaluation may not reflect current state",
            resource.resource_id, age_hours, DEFAULT_STALE_AFTER_HOURS
        ),
        evidence: json!({
            "last_refreshed": resource.last_refreshed,
            "age_hours": age_hours,
            "stale_after_hours": DEFAULT_STALE_AFTER_HOURS,
        }),
    })
}

/// Read a string field from the normalized `resource_data` JSON object.
pub fn data_str(resource_data: &Value, key: &str) -> Option<String> {
    resource_data
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

/// Look up a tag value. Supports both shapes that collectors persist:
/// an object map `{"Owner": "x"}` and an AWS-style array
/// `[{"Key": "Owner", "Value": "x"}]` (or lowercase `key`/`value`).
/// Tag key comparison is case-insensitive.
pub fn tag_value(tags: &Value, key: &str) -> Option<String> {
    let wanted = key.to_ascii_lowercase();
    match tags {
        Value::Object(map) => map
            .iter()
            .find(|(k, _)| k.to_ascii_lowercase() == wanted)
            .and_then(|(_, v)| v.as_str().map(|s| s.to_string())),
        Value::Array(entries) => entries.iter().find_map(|entry| {
            let k = entry.get("Key").or_else(|| entry.get("key"))?.as_str()?;
            if k.to_ascii_lowercase() == wanted {
                entry
                    .get("Value")
                    .or_else(|| entry.get("value"))?
                    .as_str()
                    .map(|s| s.to_string())
            } else {
                None
            }
        }),
        _ => None,
    }
}

pub fn has_any_tag(tags: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|k| tag_value(tags, k).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_value_supports_object_map_and_key_value_array_case_insensitively() {
        let map = json!({"Owner": "sre"});
        assert_eq!(tag_value(&map, "owner").as_deref(), Some("sre"));
        let array =
            json!([{"Key": "Cost-Center", "Value": "cc-1"}, {"key": "team", "value": "db"}]);
        assert_eq!(tag_value(&array, "cost-center").as_deref(), Some("cc-1"));
        assert_eq!(tag_value(&array, "TEAM").as_deref(), Some("db"));
        assert_eq!(tag_value(&array, "missing"), None);
        assert_eq!(tag_value(&json!(null), "owner"), None);
    }
}
