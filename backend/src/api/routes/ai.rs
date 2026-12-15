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

use crate::controllers::ai;
use actix_web::{web, HttpResponse};

pub fn configure(cfg: &mut web::ServiceConfig) {
    let scope = web::scope("/api/ai")
        .route("/analyze", web::post().to(unsupported))
        .route("/generate", web::post().to(unsupported))
        .route("/summary", web::post().to(unsupported))
        .route("/explain", web::post().to(unsupported))
        .route("/chat", web::post().to(ai::chat))
        .route("/chat/stream", web::post().to(ai::chat_stream))
        .route(
            "/analyze/rds/{id}/{workflow}",
            web::get().to(ai::analyze_rds_instance),
        )
        .route(
            "/analyze/rds/question",
            web::post().to(ai::answer_rds_question),
        )
        .route(
            "/analyze/mysql/{id}/{workflow}",
            web::get().to(ai::analyze_database_triage),
        )
        .route(
            "/analyze/postgres/{id}/{workflow}",
            web::get().to(ai::analyze_database_triage),
        );

    cfg.service(scope);
}

async fn unsupported() -> HttpResponse {
    HttpResponse::NotImplemented().json(serde_json::json!({
        "error": "NOT_IMPLEMENTED",
        "message": "This operation has no configured analysis workflow."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{http::StatusCode, test, App};

    #[actix_web::test]
    async fn unsupported_endpoints_never_return_sample_evidence() {
        let app = test::init_service(App::new().configure(configure)).await;
        for route in ["analyze", "generate", "summary", "explain"] {
            let req = test::TestRequest::post()
                .uri(&format!("/api/ai/{route}"))
                .to_request();
            assert_eq!(
                test::call_service(&app, req).await.status(),
                StatusCode::NOT_IMPLEMENTED
            );
        }
    }
}
