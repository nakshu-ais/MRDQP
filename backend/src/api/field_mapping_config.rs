use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::field_mapping_config::{FieldMappingConfig, FieldMappingConfigUpsert};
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
    pub schema_id: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<FieldMappingConfig>>> {
    let rows: Vec<FieldMappingConfig> = sqlx::query_as::<_, FieldMappingConfig>(
        r#"
        SELECT * FROM FIELD_MAPPING_CONFIG
        WHERE ($1 IS NULL OR source_system = $1)
          AND ($2 IS NULL OR feed_type = $2)
          AND ($3 IS NULL OR schema_id = $3)
        ORDER BY schema_id, mapping_id
        "#,
    )
    .bind(&q.source_system)
    .bind(&q.feed_type)
    .bind(q.schema_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<FieldMappingConfig>> {
    let row: Option<FieldMappingConfig> =
        sqlx::query_as::<_, FieldMappingConfig>("SELECT * FROM FIELD_MAPPING_CONFIG WHERE mapping_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(mut body): Json<FieldMappingConfigUpsert>,
) -> AppResult<Json<FieldMappingConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate(&mut body)?;
    let rule = body.transformation_rule.as_ref().map(|v| v.to_string());

    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO FIELD_MAPPING_CONFIG (
            source_system, feed_type, schema_id, mapping_group, source_column,
            target_column, data_type, mandatory_flag, default_value,
            transformation_rule, effective_date, expiry_date, mapping_version,
            active_flag, created_by
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
        RETURNING mapping_id
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(body.schema_id)
    .bind(&body.mapping_group)
    .bind(&body.source_column)
    .bind(&body.target_column)
    .bind(&body.data_type)
    .bind(if body.mandatory_flag.unwrap_or(false) { 1 } else { 0 })
    .bind(&body.default_value)
    .bind(&rule)
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .bind(body.mapping_version.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&user.0.username)
    .fetch_one(&state.pool)
    .await?;

    let row: FieldMappingConfig =
        sqlx::query_as::<_, FieldMappingConfig>("SELECT * FROM FIELD_MAPPING_CONFIG WHERE mapping_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(mut body): Json<FieldMappingConfigUpsert>,
) -> AppResult<Json<FieldMappingConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate(&mut body)?;
    let rule = body.transformation_rule.as_ref().map(|v| v.to_string());

    let result = sqlx::query(
        r#"
        UPDATE FIELD_MAPPING_CONFIG SET
            source_system = $1, feed_type = $2, schema_id = $3, mapping_group = $4,
            source_column = $5, target_column = $6, data_type = $7,
            mandatory_flag = $8, default_value = $9, transformation_rule = $10,
            effective_date = $11, expiry_date = $12, mapping_version = $13,
            active_flag = $14
        WHERE mapping_id = $15
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(body.schema_id)
    .bind(&body.mapping_group)
    .bind(&body.source_column)
    .bind(&body.target_column)
    .bind(&body.data_type)
    .bind(if body.mandatory_flag.unwrap_or(false) { 1 } else { 0 })
    .bind(&body.default_value)
    .bind(&rule)
    .bind(&body.effective_date)
    .bind(&body.expiry_date)
    .bind(body.mapping_version.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    let row: FieldMappingConfig =
        sqlx::query_as::<_, FieldMappingConfig>("SELECT * FROM FIELD_MAPPING_CONFIG WHERE mapping_id = $1")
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
    let result = sqlx::query("UPDATE FIELD_MAPPING_CONFIG SET active_flag = 0 WHERE mapping_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn validate(body: &mut FieldMappingConfigUpsert) -> AppResult<()> {
    // Accept common aliases and normalize to the canonical vocabulary so every
    // stored row uses one spelling (the engines also normalize, belt-and-braces).
    body.data_type = match body.data_type.to_ascii_uppercase().as_str() {
        "TEXT" | "VARCHAR" | "CHAR" | "STRING" => "STRING",
        "NUMERIC" | "FLOAT" | "DOUBLE" | "REAL" | "DECIMAL" => "DECIMAL",
        "INT" | "BIGINT" | "INTEGER" => "INTEGER",
        "BOOL" | "BOOLEAN" => "BOOLEAN",
        "TIMESTAMP" | "DATETIME" => "DATETIME",
        "DATE" => "DATE",
        other => {
            return Err(AppError::BadRequest(format!(
                "data_type must be one of STRING/INTEGER/DECIMAL/DATE/DATETIME/BOOLEAN \
                (aliases TEXT/NUMERIC/INT/FLOAT/BOOL/TIMESTAMP accepted; got {other})"
            )))
        }
    }
    .to_string();
    if body.source_column.is_empty() || body.target_column.is_empty() {
        return Err(AppError::BadRequest("source_column and target_column required".into()));
    }
    Ok(())
}
