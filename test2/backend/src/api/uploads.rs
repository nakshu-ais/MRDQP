use axum::extract::{Multipart, Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::feed_upload::FeedUpload;
use crate::models::staging_record::StagingRecord;
use crate::services::ingestion::{self, StageRequest};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(upload))
        .route("/{feed_id}", get(by_id).delete(delete_feed))
        .route("/{feed_id}/staging", get(staging))
}

/// Statuses whose data never reached (or no longer lives in) active target
/// tables — safe to hard-delete. LOADED/CERTIFIED/CONSUMED/RELOADED are
/// refused: revert first, then delete.
const DELETABLE: &[&str] = &[
    "UPLOADED", "VALIDATING", "VALIDATION_FAILED", "VALIDATED", "LOAD_FAILED", "REVERTED",
];

#[derive(Debug, Serialize)]
pub struct DeleteResponse {
    pub feed_id: String,
    pub status_was: String,
    pub file_removed: bool,
}

async fn delete_feed(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
) -> AppResult<Json<DeleteResponse>> {
    if !(user.has_role("ADMINISTRATOR") || user.has_role("OPERATIONS_USER")) {
        return Err(AppError::Forbidden);
    }

    let feed: Option<FeedUpload> =
        sqlx::query_as::<_, FeedUpload>("SELECT * FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(&feed_id)
            .fetch_optional(&state.pool)
            .await?;
    let feed = feed.ok_or(AppError::NotFound)?;

    if !DELETABLE.contains(&feed.status.as_str()) {
        return Err(AppError::Conflict(format!(
            "feed is {} — only {} can be deleted. Revert loaded feeds first.",
            feed.status,
            DELETABLE.join("/")
        )));
    }

    // A reload references this feed via parent_feed_id — deleting would orphan
    // the lineage chain (and violate the FK). Refuse with a pointer.
    let (children,): (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE parent_feed_id = $1",
    )
    .bind(&feed_id)
    .fetch_one(&state.pool)
    .await?;
    if children > 0 {
        return Err(AppError::Conflict(format!(
            "{children} reload(s) reference this feed as parent_feed_id — delete those first"
        )));
    }

    // DB rows go via ON DELETE CASCADE (staging, history, audit, lineage,
    // target records, validation runs/findings).
    sqlx::query("DELETE FROM FEED_UPLOAD WHERE feed_id = $1")
        .bind(&feed_id)
        .execute(&state.pool)
        .await?;

    // Physical file dir: data/uploads/<feed_id>/
    let dir = std::path::Path::new("data/uploads").join(&feed_id);
    let file_removed = tokio::fs::remove_dir_all(&dir).await.is_ok();

    Ok(Json(DeleteResponse {
        feed_id,
        status_was: feed.status,
        file_removed,
    }))
}

#[derive(Debug, Serialize)]
pub struct UploadResponse {
    pub feed: FeedUpload,
    pub parsed_record_count: i64,
    pub headers: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub source_system: Option<String>,
    pub feed_type: Option<String>,
    pub status: Option<String>,
    pub business_date: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct StagingQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct StagingPage {
    pub total: i64,
    pub records: Vec<StagingRowOut>,
}

#[derive(Debug, Serialize)]
pub struct StagingRowOut {
    pub source_row_number: i64,
    pub payload: serde_json::Value,
}

async fn list(
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<FeedUpload>>> {
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0).max(0);

    let rows: Vec<FeedUpload> = sqlx::query_as::<_, FeedUpload>(
        r#"
        SELECT * FROM FEED_UPLOAD
        WHERE ($1 IS NULL OR source_system = $1)
          AND ($2 IS NULL OR feed_type = $2)
          AND ($3 IS NULL OR status = $3)
          AND ($4 IS NULL OR business_date = $4)
        ORDER BY upload_timestamp DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(&q.source_system)
    .bind(&q.feed_type)
    .bind(&q.status)
    .bind(&q.business_date)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows))
}

async fn by_id(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    _user: AuthenticatedUser,
) -> AppResult<Json<FeedUpload>> {
    let row: Option<FeedUpload> =
        sqlx::query_as::<_, FeedUpload>("SELECT * FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(&feed_id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn staging(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    Query(q): Query<StagingQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<StagingPage>> {
    let limit = q.limit.unwrap_or(100).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0).max(0);

    let (total,): (i64,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM STAGING_RECORD WHERE feed_id = $1")
            .bind(&feed_id)
            .fetch_one(&state.pool)
            .await?;

    let rows: Vec<StagingRecord> = sqlx::query_as::<_, StagingRecord>(
        "SELECT * FROM STAGING_RECORD WHERE feed_id = $1 ORDER BY source_row_number LIMIT $2 OFFSET $3",
    )
    .bind(&feed_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    let records: Vec<StagingRowOut> = rows
        .into_iter()
        .map(|r| StagingRowOut {
            source_row_number: r.source_row_number,
            payload: serde_json::from_str(&r.raw_payload).unwrap_or(serde_json::Value::Null),
        })
        .collect();

    Ok(Json(StagingPage { total, records }))
}

async fn upload(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    mut multipart: Multipart,
) -> AppResult<Json<UploadResponse>> {
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut original_filename: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("multipart parse error: {e}")))?
    {
        let name = field
            .name()
            .ok_or_else(|| AppError::BadRequest("unnamed multipart field".into()))?
            .to_string();
        if name == "file" {
            if let Some(fname) = field.file_name() {
                original_filename = Some(fname.to_string());
            }
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("reading file bytes: {e}")))?;
            file_bytes = Some(bytes.to_vec());
        } else {
            let value = field
                .text()
                .await
                .map_err(|e| AppError::BadRequest(format!("reading field {name}: {e}")))?;
            fields.insert(name, value);
        }
    }

    let source_system = require_field(&fields, "source_system")?;
    let feed_type = require_field(&fields, "feed_type")?;
    let business_date = require_field(&fields, "business_date")?;
    let source_file_name = fields
        .get("source_file_name")
        .cloned()
        .or(original_filename.clone())
        .ok_or_else(|| AppError::BadRequest("source_file_name is required".into()))?;

    let req = StageRequest {
        source_system,
        feed_type,
        business_date,
        source_file_name,
        comments: fields.get("comments").cloned(),
        explicit_feed_id: fields.get("feed_id").cloned(),
        parent_feed_id: fields.get("parent_feed_id").cloned().filter(|s| !s.is_empty()),
        bytes: file_bytes.ok_or_else(|| AppError::BadRequest("file field is required".into()))?,
        uploaded_by: user.0.username.clone(),
    };

    let res = ingestion::stage_file(&state, req).await?;

    Ok(Json(UploadResponse {
        feed: res.feed,
        parsed_record_count: res.parsed_record_count,
        headers: res.headers,
    }))
}

fn require_field(fields: &HashMap<String, String>, name: &str) -> AppResult<String> {
    fields
        .get(name)
        .cloned()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| AppError::BadRequest(format!("{name} is required")))
}
