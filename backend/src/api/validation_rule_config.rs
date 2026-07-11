use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::validation_rule_config::{ValidationRuleConfig, ValidationRuleConfigUpsert};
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
) -> AppResult<Json<Vec<ValidationRuleConfig>>> {
    let rows: Vec<ValidationRuleConfig> = sqlx::query_as::<_, ValidationRuleConfig>(
        r#"
        SELECT * FROM VALIDATION_RULE_CONFIG
        WHERE ($1 IS NULL OR source_system = $1)
          AND ($2 IS NULL OR feed_type = $2)
          AND ($3 IS NULL OR schema_id = $3)
        ORDER BY source_system, feed_type, schema_id, rule_id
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
) -> AppResult<Json<ValidationRuleConfig>> {
    let row: Option<ValidationRuleConfig> =
        sqlx::query_as::<_, ValidationRuleConfig>("SELECT * FROM VALIDATION_RULE_CONFIG WHERE rule_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<ValidationRuleConfigUpsert>,
) -> AppResult<Json<ValidationRuleConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate(&body)?;
    let params = body.parameters.as_ref().map(|v| v.to_string());

    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO VALIDATION_RULE_CONFIG (
            source_system, feed_type, rule_name, scope, rule_type, parameters,
            severity, schema_id, version, active_flag, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING rule_id
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.rule_name)
    .bind(&body.scope)
    .bind(&body.rule_type)
    .bind(&params)
    .bind(&body.severity)
    .bind(body.schema_id)
    .bind(body.version.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&user.0.username)
    .fetch_one(&state.pool)
    .await?;

    let row: ValidationRuleConfig =
        sqlx::query_as::<_, ValidationRuleConfig>("SELECT * FROM VALIDATION_RULE_CONFIG WHERE rule_id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<ValidationRuleConfigUpsert>,
) -> AppResult<Json<ValidationRuleConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate(&body)?;
    let params = body.parameters.as_ref().map(|v| v.to_string());

    let result = sqlx::query(
        r#"
        UPDATE VALIDATION_RULE_CONFIG SET
            source_system = $1, feed_type = $2, rule_name = $3, scope = $4,
            rule_type = $5, parameters = $6, severity = $7, schema_id = $8,
            version = $9, active_flag = $10
        WHERE rule_id = $11
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.rule_name)
    .bind(&body.scope)
    .bind(&body.rule_type)
    .bind(&params)
    .bind(&body.severity)
    .bind(body.schema_id)
    .bind(body.version.unwrap_or(1))
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    let row: ValidationRuleConfig =
        sqlx::query_as::<_, ValidationRuleConfig>("SELECT * FROM VALIDATION_RULE_CONFIG WHERE rule_id = $1")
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
    let result = sqlx::query("UPDATE VALIDATION_RULE_CONFIG SET active_flag = 0 WHERE rule_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn validate(body: &ValidationRuleConfigUpsert) -> AppResult<()> {
    if !matches!(body.scope.as_str(), "FILE" | "STRUCTURAL" | "DATA_QUALITY" | "COUNT") {
        return Err(AppError::BadRequest(
            "scope must be FILE / STRUCTURAL / DATA_QUALITY / COUNT".into(),
        ));
    }
    if !matches!(body.severity.as_str(), "ERROR" | "WARNING") {
        return Err(AppError::BadRequest("severity must be ERROR or WARNING".into()));
    }
    Ok(())
}
