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

#![cfg(feature = "integration-tests")]

use crate::integration::helpers::{get_aws_credentials, get_test_account_id, TestHarness};
use serde_json::json;

#[tokio::test]
async fn iam_resources_list_flow() {
    let harness = TestHarness::new().await;

    if !harness.aws_tests_enabled() {
        eprintln!("Skipping IAM resources list test: set ENABLE_AWS_TESTS=1 to run");
        return;
    }

    harness.test_delay().await;

    let (access_key, secret_key, region, _) = get_aws_credentials();
    let account_identifier = get_test_account_id();

    // 1. Create an AWS account to use for testing
    let create_payload = json!({
        "account_id": account_identifier,
        "account_name": "IAM Test Account",
        "profile": "default",
        "default_region": region,
        "use_role": false,
        "access_key_id": access_key,
        "secret_access_key": secret_key
    });

    let create_response = harness
        .client()
        .post(&harness.build_url("/api/aws/accounts"))
        .header("Authorization", format!("Bearer {}", harness.auth_token()))
        .json(&create_payload)
        .send()
        .await
        .expect("failed to create aws account");

    assert_eq!(create_response.status().as_u16(), 201);
    let created_account: serde_json::Value = create_response.json().await.unwrap();
    let account_db_id = created_account["id"].as_str().unwrap();

    for kind in ["users", "roles", "policies", "groups"] {
        let path = format!("/api/aws/accounts/{account_identifier}/regions/{region}/iam-{kind}");
        let response = harness
            .client()
            .get(harness.build_url(&path))
            .bearer_auth(harness.auth_token())
            .send()
            .await
            .expect("failed to fetch IAM resources");

        assert_eq!(response.status().as_u16(), 200, "{path}");
        let page: serde_json::Value = response.json().await.unwrap();
        let resources = page["resources"].as_array().expect("IAM resource list");
        assert!(page["total"].as_u64().unwrap() >= resources.len() as u64);
        assert_eq!(page["page"], 0);
        assert!(page["page_size"].as_u64().unwrap() > 0);
        assert!(page["total_pages"].is_u64());
    }

    // Account management uses the database UUID, unlike the inventory routes.
    let delete_response = harness
        .client()
        .delete(&harness.build_url(&format!("/api/aws/accounts/{}", account_db_id)))
        .header("Authorization", format!("Bearer {}", harness.auth_token()))
        .send()
        .await
        .expect("failed to delete account");

    assert_eq!(delete_response.status().as_u16(), 204);
}
