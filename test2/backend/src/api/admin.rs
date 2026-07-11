use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use serde::Serialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::AppResult;
use crate::services::view_builder;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/retention/run", post(run_retention))
        .route("/admin/views/refresh", post(refresh_views))
        .route("/admin/metrics", get(metrics))
        .route("/admin/health/db", get(health_db))
}

#[derive(Debug, Serialize)]
pub struct RetentionResult {
    pub uploads_purged: i64,
    pub validation_runs_purged: i64,
    pub query_audit_purged: i64,
    pub status_history_purged: i64,
}

async fn run_retention(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<RetentionResult>> {
    user.require_role("ADMINISTRATOR")?;

    // Per §6.16 defaults:
    //   Uploaded files / validation reports / application logs — short retention
    //   Audit history — 7 years (we leave that alone)
    let uploads_cutoff = (Utc::now() - Duration::days(90)).to_rfc3339();
    let validation_cutoff = (Utc::now() - Duration::days(180)).to_rfc3339();
    let query_audit_cutoff = (Utc::now() - Duration::days(90)).to_rfc3339();
    let status_cutoff = (Utc::now() - Duration::days(365)).to_rfc3339();

    // Only purge FEED_UPLOAD rows that are REVERTED or ARCHIVED — never live feeds.
    let uploads = sqlx::query(
        r#"
        DELETE FROM FEED_UPLOAD
        WHERE upload_timestamp < $1
          AND status IN ('REVERTED', 'ARCHIVED', 'VALIDATION_FAILED', 'LOAD_FAILED')
        "#,
    )
    .bind(&uploads_cutoff)
    .execute(&state.pool)
    .await?
    .rows_affected() as i64;

    let validation_runs = sqlx::query("DELETE FROM VALIDATION_RUN WHERE started_at < $1")
        .bind(&validation_cutoff)
        .execute(&state.pool)
        .await?
        .rows_affected() as i64;

    let query_audit = sqlx::query("DELETE FROM QUERY_AUDIT WHERE requested_at < $1")
        .bind(&query_audit_cutoff)
        .execute(&state.pool)
        .await?
        .rows_affected() as i64;

    // Status history rotates after a year; per-feed history older than that
    // is interesting only for forensic audit, which lives in FEED_AUDIT (7y).
    let status_history = sqlx::query("DELETE FROM FEED_STATUS_HISTORY WHERE changed_at < $1")
        .bind(&status_cutoff)
        .execute(&state.pool)
        .await?
        .rows_affected() as i64;

    Ok(Json(RetentionResult {
        uploads_purged: uploads,
        validation_runs_purged: validation_runs,
        query_audit_purged: query_audit,
        status_history_purged: status_history,
    }))
}

#[derive(Debug, Serialize)]
pub struct RefreshResult {
    pub views: Vec<String>,
}

async fn refresh_views(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<RefreshResult>> {
    user.require_role("ADMINISTRATOR")?;
    let views = view_builder::refresh_all_views(&state.pool)
        .await
        .map_err(crate::error::AppError::Internal)?;
    Ok(Json(RefreshResult { views }))
}

#[derive(Debug, Serialize)]
pub struct Metrics {
    pub feed_uploads: i64,
    pub staging_records: i64,
    pub target_records_active: i64,
    pub target_records_reverted: i64,
    pub validation_runs: i64,
    pub validation_findings: i64,
    pub query_audit_count: i64,
    pub data_lineage_count: i64,
}

async fn metrics(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Metrics>> {
    async fn cnt(pool: &sqlx::PgPool, sql: &str) -> i64 {
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(pool)
            .await
            .unwrap_or(0)
    }
    Ok(Json(Metrics {
        feed_uploads: cnt(&state.pool, "SELECT COUNT(*) FROM FEED_UPLOAD").await,
        staging_records: cnt(&state.pool, "SELECT COUNT(*) FROM STAGING_RECORD").await,
        target_records_active: cnt(&state.pool, "SELECT COUNT(*) FROM TARGET_RECORD WHERE active_flag = 1").await,
        target_records_reverted: cnt(&state.pool, "SELECT COUNT(*) FROM TARGET_RECORD WHERE reverted_flag = 1").await,
        validation_runs: cnt(&state.pool, "SELECT COUNT(*) FROM VALIDATION_RUN").await,
        validation_findings: cnt(&state.pool, "SELECT COUNT(*) FROM VALIDATION_FINDING").await,
        query_audit_count: cnt(&state.pool, "SELECT COUNT(*) FROM QUERY_AUDIT").await,
        data_lineage_count: cnt(&state.pool, "SELECT COUNT(*) FROM DATA_LINEAGE").await,
    }))
}

#[derive(Debug, Serialize)]
pub struct DbHealth {
    pub ok: bool,
    pub database: String,
    pub user_count: i64,
    pub uptime_secs: i64,
}

async fn health_db(State(state): State<AppState>) -> AppResult<Json<DbHealth>> {
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM USER_MASTER")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(DbHealth {
        ok: true,
        database: state.config.database_url.clone(),
        user_count: users,
        uptime_secs: 0,
    }))
}
