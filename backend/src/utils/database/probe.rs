use crate::models::database::ConnectionStats;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, QueryResult, Statement};
use serde_json::{json, Value};

async fn one(db: &DatabaseConnection, sql: &str) -> Result<QueryResult, DbErr> {
    db.query_one_raw(Statement::from_string(
        db.get_database_backend(),
        sql.to_owned(),
    ))
    .await?
    .ok_or_else(|| DbErr::Custom("Missing database status".into()))
}

pub async fn stats(db: &DatabaseConnection) -> Result<ConnectionStats, DbErr> {
    match db.get_database_backend() {
        DbBackend::Postgres => {
            let row = one(db, "SELECT current_setting('max_connections')::int AS capacity,
                (SELECT count(*)::int FROM pg_stat_activity WHERE backend_type = 'client backend') AS clients,
                (SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()) AS encrypted,
                current_setting('server_encoding') AS encoding, current_setting('server_version') AS version").await?;
            Ok(ConnectionStats {
                max_connections: row.try_get("", "capacity")?,
                current_connections: row.try_get("", "clients")?,
                ssl_in_use: row.try_get("", "encrypted")?,
                server_encoding: row.try_get("", "encoding")?,
                server_version: row.try_get("", "version")?,
            })
        }
        DbBackend::MySql => {
            let row = one(db, "SELECT CAST(@@max_connections AS SIGNED) AS capacity, @@character_set_server AS encoding, VERSION() AS version").await?;
            let clients: String = one(
                db,
                "SHOW GLOBAL STATUS WHERE Variable_name = 'Threads_connected'",
            )
            .await?
            .try_get("", "Value")?;
            let cipher: String = one(db, "SHOW SESSION STATUS WHERE Variable_name = 'Ssl_cipher'")
                .await?
                .try_get("", "Value")?;
            Ok(ConnectionStats {
                max_connections: i32::try_from(row.try_get::<i64>("", "capacity")?)
                    .map_err(|_| DbErr::Custom("Invalid server capacity".into()))?,
                current_connections: clients
                    .parse()
                    .map_err(|_| DbErr::Custom("Invalid server connection count".into()))?,
                ssl_in_use: !cipher.is_empty(),
                server_encoding: row.try_get("", "encoding")?,
                server_version: row.try_get("", "version")?,
            })
        }
        _ => Err(DbErr::Custom("Unsupported database type".into())),
    }
}

const MAX_COLUMNS: usize = 10000;

pub async fn mysql_schema(db: &DatabaseConnection) -> Result<Value, DbErr> {
    let meta = one(db, "SELECT DATABASE() AS db_name, VERSION() AS version").await?;
    let rows = db
        .query_all_raw(Statement::from_string(
            DbBackend::MySql,
            format!(
        "SELECT t.TABLE_NAME, t.ENGINE, c.COLUMN_NAME, c.COLUMN_TYPE, c.IS_NULLABLE, c.COLUMN_KEY
         FROM information_schema.TABLES t JOIN information_schema.COLUMNS c
           ON c.TABLE_SCHEMA = t.TABLE_SCHEMA AND c.TABLE_NAME = t.TABLE_NAME
         WHERE t.TABLE_SCHEMA = DATABASE() AND t.TABLE_TYPE = 'BASE TABLE'
         ORDER BY BINARY t.TABLE_NAME, c.ORDINAL_POSITION LIMIT {}", MAX_COLUMNS + 1
    ),
        ))
        .await?;
    if rows.len() > MAX_COLUMNS {
        return Err(DbErr::Custom(
            "MySQL schema exceeds the 10000 column limit".into(),
        ));
    }
    let mut tables: Vec<Value> = Vec::new();
    for row in rows {
        let name: String = row.try_get("", "TABLE_NAME")?;
        if tables.last().is_none_or(|t| t["name"] != name) {
            tables.push(json!({"name": name, "engine": row.try_get::<String>("", "ENGINE")?, "columns": []}));
        }
        let columns = tables
            .last_mut()
            .and_then(|t| t["columns"].as_array_mut())
            .ok_or_else(|| DbErr::Custom("Invalid table metadata".into()))?;
        columns.push(json!({
            "name": row.try_get::<String>("", "COLUMN_NAME")?,
            "type": row.try_get::<String>("", "COLUMN_TYPE")?,
            "nullable": row.try_get::<String>("", "IS_NULLABLE")? == "YES",
            "key": row.try_get::<String>("", "COLUMN_KEY")?,
        }));
    }
    Ok(
        json!({"database_name": meta.try_get::<String>("", "db_name")?, "version": meta.try_get::<String>("", "version")?, "tables": tables}),
    )
}
