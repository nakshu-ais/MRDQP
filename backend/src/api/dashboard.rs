use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::AppResult;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/dashboard", get(dashboard))
}

#[derive(Debug, Serialize)]
pub struct Dashboard {
    pub files_uploaded_today: i64,
    pub successful_loads_today: i64,
    pub failed_loads_today: i64,
    pub reverted_feeds_today: i64,
    pub pending_validation: i64,
    pub records_loaded_today: i64,
    pub validation_errors_today: i64,
    pub validation_warnings_today: i64,
    pub active_feeds_total: i64,
    pub last_activity: Option<String>,
}

async fn dashboard(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Dashboard>> {
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let today_like = format!("{today}%");

    let files_uploaded_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE upload_timestamp LIKE $1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let successful_loads_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM FEED_AUDIT WHERE action='LOAD' AND action_at LIKE $1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let failed_loads_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE status='LOAD_FAILED' AND upload_timestamp LIKE $1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let reverted_feeds_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM REVERT_HISTORY WHERE reverted_at LIKE $1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let pending_validation: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE status IN ('UPLOADED','VALIDATING')",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let records_loaded_today: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(1),0) FROM TARGET_RECORD WHERE load_timestamp LIKE $1 AND active_flag = 1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let validation_errors_today: i64 = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(error_count), 0) FROM VALIDATION_RUN WHERE started_at LIKE $1
        "#,
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let validation_warnings_today: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(warning_count), 0) FROM VALIDATION_RUN WHERE started_at LIKE $1",
    )
    .bind(&today_like)
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let active_feeds_total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE status IN ('LOADED','CERTIFIED','CONSUMED','RELOADED')",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);

    let last_activity: Option<String> = sqlx::query_scalar(
        "SELECT MAX(action_at) FROM FEED_AUDIT",
    )
    .fetch_one(&state.pool)
    .await
    .ok();

    Ok(Json(Dashboard {
        files_uploaded_today,
        successful_loads_today,
        failed_loads_today,
        reverted_feeds_today,
        pending_validation,
        records_loaded_today,
        validation_errors_today,
        validation_warnings_today,
        active_feeds_total,
        last_activity,
    }))
}
