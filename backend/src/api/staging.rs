use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/staging/{schema_id}/promote", post(promote))
        .route("/staging/{schema_id}/drop", post(drop_staging))
}

#[derive(Debug, Serialize)]
pub struct PromoteResponse {
    pub schema_id: i64,
    pub promoted: bool,
    pub rows_kept: i64,
}

#[derive(Debug, Serialize)]
pub struct DropResponse {
    pub schema_id: i64,
    pub target_rows_deleted: i64,
    pub lineage_rows_deleted: i64,
    pub view_dropped: String,
}

/// Promote a staging schema to normal (production) status. Sets is_staging=0 so
/// subsequent loads land into the same schema unchanged. Existing loaded data
/// stays in place — the promotion is a purely metadata flip.
async fn promote(
    State(state): State<AppState>,
    Path(schema_id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<Json<PromoteResponse>> {
    user.require_role("ADMINISTRATOR")?;

    let (is_staging_before,): (Option<i64>,) = sqlx::query_as::<_, (Option<i64>,)>(
        "SELECT is_staging FROM TARGET_SCHEMA_CONFIG WHERE schema_id = $1",
    )
    .bind(schema_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound)?;

    if is_staging_before.unwrap_or(0) == 0 {
        return Err(AppError::BadRequest(
            "schema is not marked as staging (nothing to promote)".into(),
        ));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE TARGET_SCHEMA_CONFIG SET is_staging = 0 WHERE schema_id = $1")
        .bind(schema_id)
        .execute(&mut *tx)
        .await?;
    let (rows_kept,): (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM TARGET_RECORD WHERE schema_id = $1 AND active_flag = 1",
    )
    .bind(schema_id)
    .fetch_one(&mut *tx)
    .await?;
    // Audit
    sqlx::query(
        "INSERT INTO FEED_AUDIT (feed_id, action, actor, details)
         SELECT DISTINCT feed_id, 'STAGING_PROMOTE', $1, $2::text
         FROM TARGET_RECORD WHERE schema_id = $3",
    )
    .bind(&user.0.username)
    .bind(format!(r#"{{"schema_id":{schema_id},"rows_kept":{rows_kept}}}"#))
    .bind(schema_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(PromoteResponse {
        schema_id,
        promoted: true,
        rows_kept,
    }))
}

/// Drop a staging schema: hard-delete every TARGET_RECORD + DATA_LINEAGE row
/// belonging to it, drop the auto-generated SQL view, and deactivate the config.
/// Only permitted on schemas marked is_staging=1 (protects prod data).
async fn drop_staging(
    State(state): State<AppState>,
    Path(schema_id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<Json<DropResponse>> {
    user.require_role("ADMINISTRATOR")?;

    let row: Option<(Option<i64>, String, String)> =
        sqlx::query_as::<_, (Option<i64>, String, String)>(
            "SELECT is_staging, target_schema, target_table FROM TARGET_SCHEMA_CONFIG WHERE schema_id = $1",
        )
        .bind(schema_id)
        .fetch_optional(&state.pool)
        .await?;

    let (is_staging, target_schema, target_table) = row.ok_or(AppError::NotFound)?;
    if is_staging.unwrap_or(0) != 1 {
        return Err(AppError::BadRequest(
            "refusing to drop a non-staging schema — set is_staging=1 first if intentional".into(),
        ));
    }

    let view = crate::services::view_builder::view_name(&target_schema, &target_table);

    let mut tx = state.pool.begin().await?;
    let l = sqlx::query("DELETE FROM DATA_LINEAGE WHERE schema_id = $1")
        .bind(schema_id)
        .execute(&mut *tx)
        .await?;
    let t = sqlx::query("DELETE FROM TARGET_RECORD WHERE schema_id = $1")
        .bind(schema_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE TARGET_SCHEMA_CONFIG SET active_flag = 0 WHERE schema_id = $1")
        .bind(schema_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(&format!(r#"DROP VIEW IF EXISTS "{view}""#))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(Json(DropResponse {
        schema_id,
        target_rows_deleted: t.rows_affected() as i64,
        lineage_rows_deleted: l.rows_affected() as i64,
        view_dropped: view,
    }))
}
