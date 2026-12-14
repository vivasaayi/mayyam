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

use std::sync::Arc;

use actix_web::{http::StatusCode, test, web, App};
use mayyam::controllers::llm_model::LlmModelController;
use mayyam::repositories::llm_model::LlmProviderModelRepository;
use sea_orm::{ConnectionTrait, Database, DbBackend, Statement};
use serde_json::json;
use uuid::Uuid;

#[actix_web::test]
async fn llm_tool_call_trace_inventory_pillar_reports_contract() {
    let db = Database::connect("sqlite::memory:?cache=shared")
        .await
        .expect("connect sqlite");
    db.execute_raw(Statement::from_string(
        DbBackend::Sqlite,
        r#"
        CREATE TABLE llm_provider_models (
            id TEXT PRIMARY KEY NOT NULL,
            provider_id TEXT NOT NULL,
            model_name TEXT NOT NULL,
            model_config TEXT NOT NULL,
            enabled BOOLEAN NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )
        "#
        .to_string(),
    ))
    .await
    .expect("create llm_provider_models");

    let repo = Arc::new(LlmProviderModelRepository::new(Arc::new(db)));
    repo.create(
        Uuid::new_v4(),
        "deepseek-agent".to_string(),
        json!({
            "owner": "sre-ai",
            "labels": ["cost-center=ai-platform"],
            "tool_call_trace_count": 1000,
            "failed_tool_call_count": 3,
            "estimated_monthly_trace_cost_usd": 50.0,
            "monthly_trace_budget_usd": 100.0,
            "trace_sampling_policy": "sample all failed calls and 10 percent success",
            "trace_replay_enabled": true,
            "approved_tool_registry": "ops-readonly-tools",
            "audit_enabled": true,
            "trace_redaction_policy": "redact prompt, response, and tool args"
        }),
        true,
    )
    .await
    .expect("create healthy tool call trace route");
    repo.create(
        Uuid::new_v4(),
        "untraced-agent".to_string(),
        json!({"estimated_monthly_trace_cost_usd": 1200.0}),
        true,
    )
    .await
    .expect("create incomplete tool call trace route");

    let controller = Arc::new(LlmModelController::new(repo));
    let app = test::init_service(App::new().app_data(web::Data::from(controller)).route(
        "/api/v1/llm-providers/tool-call-trace-inventory/pillars",
        web::get().to(LlmModelController::tool_call_trace_inventory_pillar_reports),
    ))
    .await;

    let req = test::TestRequest::get()
        .uri("/api/v1/llm-providers/tool-call-trace-inventory/pillars")
        .to_request();
    let body: serde_json::Value = test::call_and_read_body_json(&app, req).await;
    assert_eq!(body["resource_type"], "AiLlmToolCallTrace");
    assert_eq!(body["resources_evaluated"].as_u64().unwrap_or(0), 2);
    assert_eq!(body["reports"].as_array().unwrap().len(), 3);
    assert_eq!(
        body["replay_workflow"]["workflow_id"],
        "ai_llm_tool_call_trace_replay_workflow"
    );
    assert_eq!(
        body["replay_workflow"]["audit_stream"],
        "ai.llm.tool_call_trace.replay"
    );
    assert_eq!(body["replay_workflow"]["read_only_mode"], true);
    assert_eq!(body["replay_workflow"]["replay_supported"], true);
    let actions = body["replay_workflow"]["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 2);
    assert!(actions
        .iter()
        .any(|action| action["status"] == "ready_for_replay"));
    let blocked_action = actions
        .iter()
        .find(|action| action["model_name"] == "untraced-agent")
        .expect("untraced workflow action");
    assert_eq!(blocked_action["status"], "blocked_missing_evidence");
    assert!(blocked_action["required_evidence"]
        .as_array()
        .unwrap()
        .contains(&json!("trace_sample")));
    assert!(blocked_action["required_evidence"]
        .as_array()
        .unwrap()
        .contains(&json!("replay_enabled")));

    let req = test::TestRequest::get()
        .uri("/api/v1/llm-providers/tool-call-trace-inventory/pillars?pillar=resilience,security")
        .to_request();
    let body: serde_json::Value = test::call_and_read_body_json(&app, req).await;
    let reports = body["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0]["pillar"], "resilience");
    assert_eq!(reports[1]["pillar"], "security");

    let req = test::TestRequest::get()
        .uri("/api/v1/llm-providers/tool-call-trace-inventory/pillars?pillar=durability")
        .to_request();
    let response = test::call_service(&app, req).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
