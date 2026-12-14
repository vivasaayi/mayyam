use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use serde::{Deserialize, Serialize};

use crate::{errors::AppError, services::schema_grouping};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryTable {
    pub schema: String,
    pub name: String,
    pub columns: Vec<InventoryColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SchemaInventory {
    pub collected_at: DateTime<Utc>,
    pub tables: Vec<InventoryTable>,
}

fn group_columns(
    rows: Vec<(String, String, InventoryColumn)>,
    collected_at: DateTime<Utc>,
) -> SchemaInventory {
    let tables = schema_grouping::group_columns(rows);
    SchemaInventory {
        collected_at,
        tables: tables
            .into_iter()
            .map(|((schema, name), columns)| InventoryTable {
                schema,
                name,
                columns,
            })
            .collect(),
    }
}

pub async fn collect(conn: &DatabaseConnection) -> Result<SchemaInventory, AppError> {
    let rows = conn
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            r#"
        SELECT t.table_schema, t.table_name, c.column_name, c.data_type, c.is_nullable
        FROM information_schema.tables t
        JOIN information_schema.columns c ON c.table_catalog = t.table_catalog
          AND c.table_schema = t.table_schema AND c.table_name = t.table_name
        WHERE t.table_type = 'BASE TABLE'
          AND t.table_schema NOT IN ('pg_catalog', 'information_schema')
          AND t.table_schema NOT LIKE 'pg_toast%'
        ORDER BY t.table_schema, t.table_name, c.ordinal_position
    "#
            .to_owned(),
        ))
        .await
        .map_err(AppError::Database)?;
    let mut columns = Vec::with_capacity(rows.len());
    for row in rows {
        let nullable: String = row.try_get("", "is_nullable").map_err(AppError::Database)?;
        columns.push((
            row.try_get("", "table_schema")
                .map_err(AppError::Database)?,
            row.try_get("", "table_name").map_err(AppError::Database)?,
            InventoryColumn {
                name: row.try_get("", "column_name").map_err(AppError::Database)?,
                data_type: row.try_get("", "data_type").map_err(AppError::Database)?,
                nullable: nullable == "YES",
            },
        ));
    }
    Ok(group_columns(columns, Utc::now()))
}
