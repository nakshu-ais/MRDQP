use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::target_schema_config::{TargetSchemaConfig, TargetSchemaConfigUpsert};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(by_id).put(update).delete(deactivate))
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub source_system: Option<String>,
    pub feed_type: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<TargetSchemaConfig>>> {
    let rows: Vec<TargetSchemaConfig> = sqlx::query_as::<_, TargetSchemaConfig>(
        r#"
        SELECT * FROM TARGET_SCHEMA_CONFIG
        WHERE ($1 IS NULL OR source_system = $1)
          AND ($2 IS NULL OR feed_type = $2)
        ORDER BY source_system, feed_type, load_sequence
        "#,
    )
    .bind(&q.source_system)
    .bind(&q.feed_type)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<TargetSchemaConfig>> {
    let row: Option<TargetSchemaConfig> =
        sqlx::query_as::<_, TargetSchemaConfig>("SELECT * FROM TARGET_SCHEMA_CONFIG WHERE schema_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<TargetSchemaConfigUpsert>,
) -> AppResult<Json<TargetSchemaConfig>> {
    user.require_role("ADMINISTRATOR")?;
    if body.target_schema.is_empty() || body.target_table.is_empty() {
        return Err(AppError::BadRequest("target_schema and target_table required".into()));
    }

    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO TARGET_SCHEMA_CONFIG (
            source_system, feed_type, target_schema, target_table,
            load_sequence, active_flag, effective_date, expiry_date, created_by, is_staging
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING schema_id
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.target_schema)
    .bind(&body.target_table)
    .bind(body.load_sequence.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .bind(&user.0.username)
    .bind(if body.is_staging.unwrap_or(false) { 1_i64 } else { 0_i64 })
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            AppError::Conflict("target schema already configured for that effective_date".into())
        }
        _ => AppError::Sqlx(e),
    })?;

    let row: TargetSchemaConfig =
        sqlx::query_as::<_, TargetSchemaConfig>("SELECT * FROM TARGET_SCHEMA_CONFIG WHERE schema_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<TargetSchemaConfigUpsert>,
) -> AppResult<Json<TargetSchemaConfig>> {
    user.require_role("ADMINISTRATOR")?;
    let result = sqlx::query(
        r#"
        UPDATE TARGET_SCHEMA_CONFIG SET
            source_system = $1, feed_type = $2, target_schema = $3, target_table = $4,
            load_sequence = $5, active_flag = $6, effective_date = $7, expiry_date = $8
        WHERE schema_id = $9
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.target_schema)
    .bind(&body.target_table)
    .bind(body.load_sequence.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    let row: TargetSchemaConfig =
        sqlx::query_as::<_, TargetSchemaConfig>("SELECT * FROM TARGET_SCHEMA_CONFIG WHERE schema_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}

async fn deactivate(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("ADMINISTRATOR")?;
    let result = sqlx::query("UPDATE TARGET_SCHEMA_CONFIG SET active_flag = 0 WHERE schema_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
