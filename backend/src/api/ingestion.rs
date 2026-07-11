use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::services::ingestion::{self, ScanReport};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/ingestion/scan", post(scan))
}

async fn scan(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<ScanReport>> {
    if !(user.has_role("ADMINISTRATOR") || user.has_role("OPERATIONS_USER")) {
        return Err(AppError::Forbidden);
    }
    let report = ingestion::scan_all_feeds(&state, &user.0.username).await?;
    Ok(Json(report))
}
