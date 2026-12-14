use std::sync::Arc;

use actix_web::{web, HttpResponse};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use uuid::Uuid;

use crate::{
    config::Config, errors::AppError, middleware::auth::Claims, models::database::Model,
    repositories::database::DatabaseRepository, services::postgres_schema_inventory,
    utils::database::connect_to_dynamic_database,
};

async fn authorized_connection(
    id: Uuid,
    db: &Arc<DatabaseConnection>,
    config: &Config,
    claims: &Claims,
) -> Result<Model, AppError> {
    let connection = DatabaseRepository::new(db.clone(), config.clone())
        .find_by_id(id)
        .await?
        .ok_or_else(|| AppError::NotFound("Database connection not found".into()))?;
    let user_id =
        Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user identity".into()))?;
    if connection.created_by != user_id && !claims.roles.iter().any(|role| role == "admin") {
        return Err(AppError::Auth(
            "You do not have access to this database connection".into(),
        ));
    }
    if !matches!(
        connection.connection_type.as_str(),
        "postgres" | "postgresql"
    ) {
        return Err(AppError::BadRequest(
            "Schema inventory currently supports PostgreSQL connections".into(),
        ));
    }
    Ok(connection)
}

pub async fn collect_inventory(
    path: web::Path<Uuid>,
    db: web::Data<Arc<DatabaseConnection>>,
    config: web::Data<Config>,
    claims: web::ReqData<Claims>,
) -> Result<HttpResponse, AppError> {
    let id = path.into_inner();
    let connection = authorized_connection(id, db.get_ref(), config.get_ref(), &claims).await?;
    let target = connect_to_dynamic_database(&connection, config.get_ref()).await?;
    let inventory = postgres_schema_inventory::collect(&target).await?;
    let snapshot =
        serde_json::to_value(&inventory).map_err(|e| AppError::Internal(e.to_string()))?;
    db.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "INSERT INTO database_inventory_snapshots (connection_id, collected_at, snapshot) VALUES ($1, $2, $3) ON CONFLICT (connection_id) DO UPDATE SET collected_at = EXCLUDED.collected_at, snapshot = EXCLUDED.snapshot",
        vec![id.into(), inventory.collected_at.into(), snapshot.clone().into()],
    )).await.map_err(AppError::Database)?;
    Ok(HttpResponse::Ok().json(snapshot))
}

pub async fn get_inventory(
    path: web::Path<Uuid>,
    db: web::Data<Arc<DatabaseConnection>>,
    config: web::Data<Config>,
    claims: web::ReqData<Claims>,
) -> Result<HttpResponse, AppError> {
    let id = path.into_inner();
    authorized_connection(id, db.get_ref(), config.get_ref(), &claims).await?;
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT snapshot FROM database_inventory_snapshots WHERE connection_id = $1",
            vec![id.into()],
        ))
        .await
        .map_err(AppError::Database)?;
    match row {
        Some(row) => {
            let snapshot: serde_json::Value =
                row.try_get("", "snapshot").map_err(AppError::Database)?;
            Ok(HttpResponse::Ok().json(snapshot))
        }
        None => Ok(HttpResponse::NoContent().finish()),
    }
}
