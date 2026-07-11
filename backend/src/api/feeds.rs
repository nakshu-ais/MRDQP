use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::feed_upload::FeedUpload;
use crate::services::load_engine::{self, LoadResult};
use crate::services::mapping_engine::{self, MappingResult};
use crate::services::revert_engine;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/{feed_id}/preview", post(preview))
        .route("/{feed_id}/status-history", get(status_history))
        .route("/{feed_id}/load", post(load))
        .route("/{feed_id}/certify", post(certify))
        .route("/{feed_id}/consume", post(consume))
        .route("/{feed_id}/revert", post(revert))
}

#[derive(Debug, serde::Deserialize)]
pub struct RevertBody {
    pub reason: String,
}

#[derive(Debug, serde::Serialize)]
pub struct RevertResponse {
    pub feed_id: String,
    pub records_reverted: i64,
}

async fn revert(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
    Json(body): Json<RevertBody>,
) -> AppResult<Json<RevertResponse>> {
    user.require_role("ADMINISTRATOR")?;
    let reverted = revert_engine::revert(&state.pool, &feed_id, &body.reason, &user.0.username)
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(RevertResponse {
        feed_id,
        records_reverted: reverted,
    }))
}

async fn fetch_feed(state: &AppState, feed_id: &str) -> AppResult<FeedUpload> {
    let row: Option<FeedUpload> =
        sqlx::query_as::<_, FeedUpload>("SELECT * FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(feed_id)
            .fetch_optional(&state.pool)
            .await?;
    row.ok_or(AppError::NotFound)
}

async fn preview(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    _user: AuthenticatedUser,
) -> AppResult<Json<MappingResult>> {
    let feed = fetch_feed(&state, &feed_id).await?;
    let result = mapping_engine::run_for_feed(&state.pool, &feed)
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(result))
}

#[derive(Debug, serde::Serialize, sqlx::FromRow)]
struct StatusHistoryRow {
    history_id: i64,
    feed_id: String,
    from_status: Option<String>,
    to_status: String,
    changed_by: String,
    changed_at: String,
    notes: Option<String>,
}

async fn status_history(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<StatusHistoryRow>>> {
    let rows: Vec<StatusHistoryRow> = sqlx::query_as::<_, StatusHistoryRow>(
        "SELECT * FROM FEED_STATUS_HISTORY WHERE feed_id = $1 ORDER BY changed_at",
    )
    .bind(&feed_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct LoadBody {
    /// Rule IDs whose ERROR findings should be bypassed for THIS load only.
    /// The rule itself is not modified; findings are still recorded, but do not
    /// gate the load. Every bypassed rule + affected count is written to FEED_AUDIT.
    #[serde(default)]
    pub ignore_rule_ids: Vec<i64>,
}

async fn load(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
    body: Option<Json<LoadBody>>,
) -> AppResult<Json<LoadResult>> {
    user.require_role("OPERATIONS_USER").or_else(|_| user.require_role("ADMINISTRATOR"))?;
    let feed = fetch_feed(&state, &feed_id).await?;

    let ignore_rule_ids = body.map(|Json(b)| b.ignore_rule_ids).unwrap_or_default();

    // Force-load explicitly permits picking up from a VALIDATION_FAILED state.
    let allowed = matches!(feed.status.as_str(), "UPLOADED" | "VALIDATED")
        || (feed.status == "VALIDATION_FAILED" && !ignore_rule_ids.is_empty());
    if !allowed {
        return Err(AppError::Conflict(format!(
            "feed status {} — only UPLOADED or VALIDATED can be loaded (or VALIDATION_FAILED with ignore_rule_ids)",
            feed.status
        )));
    }

    load_engine::load(&state.pool, &feed, &user.0.username, &ignore_rule_ids)
        .await
        .map(Json)
        .map_err(AppError::Internal)
}

async fn certify(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("OPERATIONS_USER").or_else(|_| user.require_role("ADMINISTRATOR"))?;
    load_engine::certify(&state.pool, &feed_id, &user.0.username)
        .await
        .map_err(AppError::Internal)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn consume(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("OPERATIONS_USER").or_else(|_| user.require_role("ADMINISTRATOR"))?;
    load_engine::consume(&state.pool, &feed_id, &user.0.username)
        .await
        .map_err(AppError::Internal)?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}
