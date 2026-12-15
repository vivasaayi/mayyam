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

use crate::{
    config::Config,
    errors::AppError,
    models::database::{ConnectionTestResult, DatabaseQueryRequest, DatabaseQueryResponse, Model},
    services::postgres_schema_inventory,
    utils::database::{connect_to_dynamic_database, probe},
};
use std::time::{Duration, Instant};
use tokio::time::timeout;

mod query;
pub(crate) mod triage;

pub struct DatabaseService {
    config: Config,
}

impl DatabaseService {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    pub async fn execute_query(
        &self,
        target: &Model,
        request: &DatabaseQueryRequest,
    ) -> Result<DatabaseQueryResponse, AppError> {
        if request.params.is_some() || request.analyze.unwrap_or(false) {
            return Err(AppError::NotImplemented(
                "Query parameters and ANALYZE are unavailable".into(),
            ));
        }
        // The UI requests an optional plan on every SELECT. Leave it absent
        // until the engine supplies a measured plan.
        let conn = connect_to_dynamic_database(target, &self.config).await?;
        timeout(Duration::from_secs(15), query::run(&conn, &request.query))
            .await
            .map_err(|_| AppError::ExternalService("Query timed out".into()))?
            .map_err(|reason| AppError::BadRequest(reason.into()))
    }

    pub async fn test_connection(
        &self,
        conn_model: &Model,
    ) -> Result<ConnectionTestResult, AppError> {
        let start = Instant::now();
        let conn = connect_to_dynamic_database(conn_model, &self.config).await?;
        let result = timeout(Duration::from_secs(10), probe::stats(&conn))
            .await
            .map_err(|_| AppError::ExternalService("Database status timed out".into()))??;
        Ok(ConnectionTestResult {
            success: true,
            message: format!(
                "Successfully connected to {} database",
                conn_model.connection_type
            ),
            latency_ms: Some(start.elapsed().as_millis() as u64),
            version_info: Some(result.server_version.clone()),
            connection_stats: Some(result),
        })
    }

    pub async fn get_schema(&self, conn_model: &Model) -> Result<serde_json::Value, AppError> {
        let conn = connect_to_dynamic_database(conn_model, &self.config).await?;
        timeout(Duration::from_secs(30), async {
            match conn_model.connection_type.to_ascii_lowercase().as_str() {
                "mysql" | "aurora-mysql" => {
                    probe::mysql_schema(&conn).await.map_err(AppError::Database)
                }
                "postgres" | "postgresql" => {
                    let inventory = postgres_schema_inventory::collect(&conn).await?;
                    serde_json::to_value(inventory).map_err(|e| AppError::Internal(e.to_string()))
                }
                _ => Err(AppError::BadRequest("Unsupported database type".into())),
            }
        })
        .await
        .map_err(|_| AppError::ExternalService("Schema collection timed out".into()))?
    }
}
