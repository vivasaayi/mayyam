use crate::models::database;
use sea_orm::{
    sea_query::{ExprTrait, Func},
    ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Select,
};
use uuid::Uuid;

pub(super) fn scoped(owner: Option<Uuid>) -> Select<database::Entity> {
    let all = database::Entity::find();
    match owner {
        Some(id) => all.filter(database::Column::CreatedBy.eq(id)),
        None => all,
    }
}

/// Resume after the last attempted ID and wrap once. Each query is bounded,
/// including when the previous target was deleted between cycles.
pub(super) async fn mysql_page(
    db: &DatabaseConnection,
    cursor: Option<Uuid>,
    limit: u64,
) -> Result<Vec<database::Model>, DbErr> {
    let query = database::Entity::find()
        .filter(
            Func::lower(database::Column::ConnectionType.into_expr())
                .is_in(["mysql", "aurora-mysql"]),
        )
        .order_by_asc(database::Column::Id);
    let Some(id) = cursor else {
        return query.limit(limit).all(db).await;
    };
    let mut rows = query
        .clone()
        .filter(database::Column::Id.gt(id))
        .limit(limit)
        .all(db)
        .await?;
    let remaining = limit - rows.len() as u64;
    if remaining > 0 {
        rows.extend(
            query
                .filter(database::Column::Id.lte(id))
                .limit(remaining)
                .all(db)
                .await?,
        );
    }
    Ok(rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ActiveModelTrait, ConnectionTrait, Database, Schema};

    #[tokio::test]
    async fn scopes_access_and_rotates_mysql_without_skipping_or_repeating() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let backend = db.get_database_backend();
        db.execute_raw(
            backend.build(&Schema::new(backend).create_table_from_entity(database::Entity)),
        )
        .await
        .unwrap();
        let owner = Uuid::new_v4();
        for (i, engine) in ["mysql", "postgres", "Aurora-MySQL", "MYSQL", "mysql"]
            .iter()
            .enumerate()
        {
            let now = chrono::Utc::now();
            let record = database::Model {
                id: Uuid::from_u128(i as u128 + 1),
                name: format!("db{i}"),
                connection_type: engine.to_string(),
                host: "localhost".into(),
                port: 3306,
                username: None,
                password_encrypted: None,
                database_name: None,
                ssl_mode: None,
                cluster_mode: None,
                created_by: if i == 0 { owner } else { Uuid::new_v4() },
                created_at: now,
                updated_at: now,
                last_connected_at: None,
                connection_status: None,
            };
            database::Entity::insert(database::ActiveModel::from(record).reset_all())
                .exec(&db)
                .await
                .unwrap();
        }
        let visible = scoped(Some(owner)).all(&db).await.unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].name, "db0");
        assert_eq!(scoped(None).all(&db).await.unwrap().len(), 5);
        assert!(scoped(Some(owner))
            .filter(database::Column::Id.eq(Uuid::from_u128(2)))
            .one(&db)
            .await
            .unwrap()
            .is_none());
        let mut cursor = None;
        let mut seen = Vec::new();
        for _ in 0..3 {
            let rows = mysql_page(&db, cursor, 3).await.unwrap();
            cursor = rows.last().map(|row| row.id);
            seen.extend(rows.into_iter().map(|row| row.id.as_u128()));
        }
        assert_eq!(seen, [1, 3, 4, 5, 1, 3, 4, 5, 1]);
        assert_eq!(mysql_page(&db, cursor, 10).await.unwrap().len(), 4);
    }
}
