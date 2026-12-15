use crate::models::database::DatabaseQueryResponse;
use futures::TryStreamExt;
use sea_orm::{
    AccessMode, DatabaseConnection, DbBackend, QueryResult, Statement, StreamTrait,
    TransactionTrait,
};
use serde_json::Value;
use sqlparser::{
    ast::{SetExpr, Statement as Sql},
    dialect::{Dialect, MySqlDialect, PostgreSqlDialect},
    parser::Parser,
};
use std::time::Instant;

const MAX_ROWS: usize = 1000;
const MAX_BYTES: usize = 2 * 1024 * 1024;

fn validate(backend: DbBackend, query: &str) -> Result<(), &'static str> {
    if query.len() > 32768 {
        return Err("Query exceeds 32 KiB");
    }
    let dialect: &dyn Dialect = match backend {
        DbBackend::MySql => &MySqlDialect {},
        DbBackend::Postgres => &PostgreSqlDialect {},
        _ => return Err("Unsupported database type"),
    };
    let statements = Parser::parse_sql(dialect, query).map_err(|_| "Unsupported SQL syntax")?;
    match statements.as_slice() {
        [Sql::Query(q)]
            if q.with.is_none()
                && q.locks.is_empty()
                && matches!(q.body.as_ref(), SetExpr::Select(select) if select.into.is_none()) =>
        {
            Ok(())
        }
        [Sql::ShowTables { .. } | Sql::ShowColumns { .. } | Sql::ExplainTable { .. }]
            if backend == DbBackend::MySql =>
        {
            Ok(())
        }
        _ => Err("Use one simple read-only SELECT statement"),
    }
}

fn cell(row: &QueryResult, index: usize) -> Result<Value, &'static str> {
    macro_rules! decode {
        ($($ty:ty),*) => {
            $(if let Ok(value) = row.try_get_by_index::<Option<$ty>>(index) {
                return serde_json::to_value(value).map_err(|_|"Invalid column value");
            })*
        }
    }
    decode!(
        String,
        i32,
        i64,
        u64,
        u32,
        i16,
        u16,
        i8,
        u8,
        bool,
        f64,
        f32,
        chrono::NaiveDateTime,
        chrono::DateTime<chrono::Utc>,
        chrono::NaiveDate,
        uuid::Uuid,
        Value
    );
    Err("Unsupported column type. Cast the column to text")
}

pub async fn run(
    db: &DatabaseConnection,
    sql: &str,
) -> Result<DatabaseQueryResponse, &'static str> {
    let started = Instant::now();
    let backend = db.get_database_backend();
    validate(backend, sql)?;
    // The database role must also be least-privilege. Parsing alone cannot
    // determine the side effects of server-defined functions.
    let txn = db
        .begin_with_config(None, Some(AccessMode::ReadOnly))
        .await
        .map_err(|_| "Read-only transaction unavailable")?;
    let mut rows = Vec::new();
    let mut columns = vec![];
    let mut bytes = 0;
    {
        let mut stream = txn
            .stream_raw(Statement::from_string(backend, sql.to_owned()))
            .await
            .map_err(|_| "Query unavailable")?;
        while let Some(row) = stream
            .try_next()
            .await
            .map_err(|_| "Database rejected the query")?
        {
            if rows.len() >= MAX_ROWS {
                return Err("Result exceeds 1000 rows. Use LIMIT");
            }
            if rows.is_empty() {
                columns = row.column_names();
                if columns.len() > 256 {
                    return Err("Result exceeds 256 columns");
                }
                if columns
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != columns.len()
                {
                    return Err("Duplicate column names. Use distinct aliases");
                }
            }
            let mut obj = serde_json::Map::new();
            for (i, key) in columns.iter().enumerate() {
                obj.insert(key.clone(), cell(&row, i)?);
            }
            let value = Value::Object(obj);
            bytes += serde_json::to_vec(&value).map_err(|_| "Invalid row")?.len();
            if bytes > MAX_BYTES {
                return Err("Query results exceed 2 MiB");
            }
            rows.push(value);
        }
    }
    txn.rollback()
        .await
        .map_err(|_| "Could not close query transaction")?;
    Ok(DatabaseQueryResponse {
        columns,
        row_count: rows.len(),
        rows,
        execution_time_ms: started.elapsed().as_millis() as u64,
        query_plan: None,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_read_only_statement() {
        for backend in [DbBackend::Postgres, DbBackend::MySql] {
            for query in [
                "",
                "SELECT 1; SELECT 2",
                "DELETE FROM t",
                "DROP TABLE t",
                "SELECT * INTO copy FROM t",
                "SELECT * FROM t FOR UPDATE",
            ] {
                assert!(validate(backend, query).is_err(), "{query}");
            }
            assert!(validate(backend, "SELECT 'a;b' AS value;").is_ok());
        }
    }
}
