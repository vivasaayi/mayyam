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

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, Statement};

#[async_trait]
pub trait DatabaseConnectionExt {
    async fn query_one(&self, stmt: Statement) -> Result<QueryRow, DbErr>;
    async fn query_all(&self, stmt: Statement) -> Result<Vec<QueryRow>, DbErr>;
}

#[async_trait]
impl DatabaseConnectionExt for DatabaseConnection {
    async fn query_one(&self, stmt: Statement) -> Result<QueryRow, DbErr> {
        self.query_one_raw(stmt)
            .await?
            .map(QueryRow)
            .ok_or_else(|| DbErr::RecordNotFound("No measurement returned".into()))
    }

    async fn query_all(&self, stmt: Statement) -> Result<Vec<QueryRow>, DbErr> {
        Ok(self
            .query_all_raw(stmt)
            .await?
            .into_iter()
            .map(QueryRow)
            .collect())
    }
}

pub struct QueryRow(sea_orm::QueryResult);

impl QueryRow {
    pub fn try_get<T: sea_orm::TryGetable, S: AsRef<str>>(&self, column: S) -> Result<T, DbErr> {
        self.0.try_get("", column.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{Database, DbBackend};

    #[tokio::test]
    async fn returns_actual_values_and_no_synthetic_rows() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let sql = |text: &str| Statement::from_string(DbBackend::Sqlite, text.to_string());
        let row = DatabaseConnectionExt::query_one(&db, sql("SELECT 27 AS hits"))
            .await
            .unwrap();
        assert_eq!(row.try_get::<i64, _>("hits").unwrap(), 27);
        assert!(row.try_get::<i64, _>("missing").is_err());
        assert!(
            DatabaseConnectionExt::query_all(&db, sql("SELECT 1 WHERE false"))
                .await
                .unwrap()
                .is_empty()
        );
    }
}
