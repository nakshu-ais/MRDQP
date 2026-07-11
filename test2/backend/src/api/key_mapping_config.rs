use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::key_mapping_config::{KeyMappingConfig, KeyMappingConfigUpsert};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(by_id).put(update).delete(deactivate))
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub schema_id: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<KeyMappingConfig>>> {
    let rows: Vec<KeyMappingConfig> = sqlx::query_as::<_, KeyMappingConfig>(
        r#"
        SELECT * FROM KEY_MAPPING_CONFIG
        WHERE ($1 IS NULL OR schema_id = $1)
        ORDER BY schema_id, key_type, key_name, key_sequence
        "#,
    )
    .bind(q.schema_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<KeyMappingConfig>> {
    let row: Option<KeyMappingConfig> =
        sqlx::query_as::<_, KeyMappingConfig>("SELECT * FROM KEY_MAPPING_CONFIG WHERE key_mapping_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<KeyMappingConfigUpsert>,
) -> AppResult<Json<KeyMappingConfig>> {
    user.require_role("ADMINISTRATOR")?;
    if !matches!(body.key_type.as_str(), "PRIMARY" | "CANDIDATE") {
        return Err(AppError::BadRequest("key_type must be PRIMARY or CANDIDATE".into()));
    }

    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO KEY_MAPPING_CONFIG (
            schema_id, key_type, key_name, column_name,
            key_sequence, active_flag, effective_date, expiry_date
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING key_mapping_id
        "#,
    )
    .bind(body.schema_id)
    .bind(&body.key_type)
    .bind(&body.key_name)
    .bind(&body.column_name)
    .bind(body.key_sequence.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .fetch_one(&state.pool)
    .await?;

    let row: KeyMappingConfig =
        sqlx::query_as::<_, KeyMappingConfig>("SELECT * FROM KEY_MAPPING_CONFIG WHERE key_mapping_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<KeyMappingConfigUpsert>,
) -> AppResult<Json<KeyMappingConfig>> {
    user.require_role("ADMINISTRATOR")?;
    let result = sqlx::query(
        r#"
        UPDATE KEY_MAPPING_CONFIG SET
            schema_id = $1, key_type = $2, key_name = $3, column_name = $4,
            key_sequence = $5, active_flag = $6, effective_date = $7, expiry_date = $8
        WHERE key_mapping_id = $9
        "#,
    )
    .bind(body.schema_id)
    .bind(&body.key_type)
    .bind(&body.key_name)
    .bind(&body.column_name)
    .bind(body.key_sequence.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    let row: KeyMappingConfig =
        sqlx::query_as::<_, KeyMappingConfig>("SELECT * FROM KEY_MAPPING_CONFIG WHERE key_mapping_id = $1")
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
    let result = sqlx::query("UPDATE KEY_MAPPING_CONFIG SET active_flag = 0 WHERE key_mapping_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
