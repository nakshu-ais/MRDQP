use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::feed_type_config::{FeedTypeConfig, FeedTypeConfigUpsert};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(by_id).put(update).delete(deactivate))
}

async fn list(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<FeedTypeConfig>>> {
    let rows: Vec<FeedTypeConfig> = sqlx::query_as::<_, FeedTypeConfig>(
        "SELECT * FROM FEED_TYPE_CONFIG ORDER BY source_system, feed_type",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<FeedTypeConfig>> {
    let row: Option<FeedTypeConfig> =
        sqlx::query_as::<_, FeedTypeConfig>("SELECT * FROM FEED_TYPE_CONFIG WHERE feed_config_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<FeedTypeConfigUpsert>,
) -> AppResult<Json<FeedTypeConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate_body(&body)?;

    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO FEED_TYPE_CONFIG (
            source_system, feed_type, file_format, delimiter, header_row_number,
            naming_pattern, max_file_size_bytes, max_record_count,
            duplicate_load_mode, allow_reload, allow_feed_id_reuse,
            retention_days, downstream_consumption, active_flag, created_by,
            drop_folder_path, auto_ingest_mode
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
        RETURNING feed_config_id
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.file_format)
    .bind(&body.delimiter)
    .bind(body.header_row_number.unwrap_or(1))
    .bind(&body.naming_pattern)
    .bind(body.max_file_size_bytes)
    .bind(body.max_record_count)
    .bind(body.duplicate_load_mode.clone().unwrap_or_else(|| "STRICT".to_string()))
    .bind(if body.allow_reload.unwrap_or(true) { 1 } else { 0 })
    .bind(if body.allow_feed_id_reuse.unwrap_or(false) { 1 } else { 0 })
    .bind(body.retention_days.unwrap_or(90))
    .bind(if body.downstream_consumption.unwrap_or(true) { 1 } else { 0 })
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&user.0.username)
    .bind(&body.drop_folder_path)
    .bind(body.auto_ingest_mode.clone().unwrap_or_else(|| "STAGE_ONLY".to_string()))
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            AppError::Conflict(format!("{} / {} already configured", body.source_system, body.feed_type))
        }
        _ => AppError::Sqlx(e),
    })?;

    let row: FeedTypeConfig = sqlx::query_as::<_, FeedTypeConfig>(
        "SELECT * FROM FEED_TYPE_CONFIG WHERE feed_config_id = $1",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<FeedTypeConfigUpsert>,
) -> AppResult<Json<FeedTypeConfig>> {
    user.require_role("ADMINISTRATOR")?;
    validate_body(&body)?;

    let now = chrono::Utc::now().to_rfc3339();
    let result = sqlx::query(
        r#"
        UPDATE FEED_TYPE_CONFIG SET
            source_system = $1, feed_type = $2, file_format = $3, delimiter = $4,
            header_row_number = $5, naming_pattern = $6, max_file_size_bytes = $7,
            max_record_count = $8, duplicate_load_mode = $9, allow_reload = $10,
            allow_feed_id_reuse = $11, retention_days = $12, downstream_consumption = $13,
            active_flag = $14, updated_at = $15, updated_by = $16,
            drop_folder_path = $17, auto_ingest_mode = $18
        WHERE feed_config_id = $19
        "#,
    )
    .bind(&body.source_system)
    .bind(&body.feed_type)
    .bind(&body.file_format)
    .bind(&body.delimiter)
    .bind(body.header_row_number.unwrap_or(1))
    .bind(&body.naming_pattern)
    .bind(body.max_file_size_bytes)
    .bind(body.max_record_count)
    .bind(body.duplicate_load_mode.clone().unwrap_or_else(|| "STRICT".to_string()))
    .bind(if body.allow_reload.unwrap_or(true) { 1 } else { 0 })
    .bind(if body.allow_feed_id_reuse.unwrap_or(false) { 1 } else { 0 })
    .bind(body.retention_days.unwrap_or(90))
    .bind(if body.downstream_consumption.unwrap_or(true) { 1 } else { 0 })
    .bind(if body.active_flag.unwrap_or(true) { 1 } else { 0 })
    .bind(&now)
    .bind(&user.0.username)
    .bind(&body.drop_folder_path)
    .bind(body.auto_ingest_mode.clone().unwrap_or_else(|| "STAGE_ONLY".to_string()))
    .bind(id)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    let row: FeedTypeConfig = sqlx::query_as::<_, FeedTypeConfig>(
        "SELECT * FROM FEED_TYPE_CONFIG WHERE feed_config_id = $1",
    )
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
    let now = chrono::Utc::now().to_rfc3339();
    let result = sqlx::query(
        "UPDATE FEED_TYPE_CONFIG SET active_flag = 0, updated_at = $1, updated_by = $2 WHERE feed_config_id = $3",
    )
    .bind(&now)
    .bind(&user.0.username)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn validate_body(body: &FeedTypeConfigUpsert) -> AppResult<()> {
    if body.source_system.is_empty() || body.feed_type.is_empty() {
        return Err(AppError::BadRequest("source_system and feed_type are required".into()));
    }
    if !matches!(body.file_format.as_str(), "CSV" | "TSV" | "PIPE" | "XLSX") {
        return Err(AppError::BadRequest("file_format must be one of CSV / TSV / PIPE / XLSX".into()));
    }
    if let Some(mode) = &body.duplicate_load_mode {
        if !matches!(mode.as_str(), "STRICT" | "FLEXIBLE") {
            return Err(AppError::BadRequest(
                "duplicate_load_mode must be STRICT or FLEXIBLE".into(),
            ));
        }
    }
    if let Some(mode) = &body.auto_ingest_mode {
        if !matches!(mode.as_str(), "STAGE_ONLY" | "AUTO_VALIDATE" | "AUTO_LOAD") {
            return Err(AppError::BadRequest(
                "auto_ingest_mode must be STAGE_ONLY, AUTO_VALIDATE, or AUTO_LOAD".into(),
            ));
        }
    }
    Ok(())
}

