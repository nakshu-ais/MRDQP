use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::models::feed_upload::FeedUpload;
use crate::services::validation_engine::{self, ValidationResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/feeds/{feed_id}/validate", post(validate_feed))
        .route("/feeds/{feed_id}/validations", get(list_runs_for_feed))
        .route("/validation-runs/{run_id}", get(run_summary))
        .route("/validation-runs/{run_id}/findings", get(run_findings))
        .route("/validation-runs/{run_id}/findings.csv", get(run_findings_csv))
        .route("/validation-runs/{run_id}/rule-summary", get(rule_summary))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct RuleSummaryRow {
    rule_id: Option<i64>,
    rule_name: String,
    severity: String,
    count: i64,
}

async fn rule_summary(
    State(state): State<AppState>,
    Path(run_id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<RuleSummaryRow>>> {
    let rows: Vec<RuleSummaryRow> = sqlx::query_as::<_, RuleSummaryRow>(
        r#"
        SELECT rule_id, rule_name, severity, COUNT(*) as count
        FROM VALIDATION_FINDING
        WHERE run_id = $1
        GROUP BY rule_id, rule_name, severity
        ORDER BY count DESC
        "#,
    )
    .bind(run_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn validate_feed(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    user: AuthenticatedUser,
) -> AppResult<Json<ValidationResult>> {
    let feed: Option<FeedUpload> =
        sqlx::query_as::<_, FeedUpload>("SELECT * FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(&feed_id)
            .fetch_optional(&state.pool)
            .await?;
    let feed = feed.ok_or(AppError::NotFound)?;

    if !matches!(feed.status.as_str(), "UPLOADED" | "VALIDATED" | "VALIDATION_FAILED") {
        return Err(AppError::Conflict(format!(
            "feed is in status {} — only UPLOADED / VALIDATED / VALIDATION_FAILED can be validated",
            feed.status
        )));
    }

    sqlx::query("UPDATE FEED_UPLOAD SET status = 'VALIDATING' WHERE feed_id = $1")
        .bind(&feed_id)
        .execute(&state.pool)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, $2, 'VALIDATING', $3)")
        .bind(&feed_id)
        .bind(&feed.status)
        .bind(&user.0.username)
        .execute(&state.pool)
        .await?;

    let result = validation_engine::run_and_persist(&state.pool, &feed, &user.0.username)
        .await
        .map_err(AppError::Internal)?;

    Ok(Json(result))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct ValidationRunSummary {
    run_id: i64,
    feed_id: String,
    started_at: String,
    completed_at: Option<String>,
    duration_ms: Option<i64>,
    overall_status: String,
    total_records: i64,
    passed_records: i64,
    failed_records: i64,
    warning_records: i64,
    error_count: i64,
    warning_count: i64,
    executed_by: String,
}

async fn list_runs_for_feed(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<ValidationRunSummary>>> {
    let rows: Vec<ValidationRunSummary> = sqlx::query_as::<_, ValidationRunSummary>(
        "SELECT * FROM VALIDATION_RUN WHERE feed_id = $1 ORDER BY started_at DESC",
    )
    .bind(&feed_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn run_summary(
    State(state): State<AppState>,
    Path(run_id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<ValidationRunSummary>> {
    let row: Option<ValidationRunSummary> = sqlx::query_as::<_, ValidationRunSummary>(
        "SELECT * FROM VALIDATION_RUN WHERE run_id = $1",
    )
    .bind(run_id)
    .fetch_optional(&state.pool)
    .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

#[derive(Debug, Deserialize)]
struct FindingsQuery {
    severity: Option<String>,
    schema_id: Option<i64>,
    source_column: Option<String>,
    target_column: Option<String>,
    rule_name: Option<String>,
    q: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct FindingRow {
    finding_id: i64,
    run_id: i64,
    feed_id: String,
    source_row_number: Option<i64>,
    schema_id: Option<i64>,
    source_column: Option<String>,
    target_column: Option<String>,
    rule_id: Option<i64>,
    rule_name: String,
    severity: String,
    message: String,
}

#[derive(Debug, Serialize)]
struct FindingsPage {
    total: i64,
    findings: Vec<FindingRow>,
}

async fn run_findings(
    State(state): State<AppState>,
    Path(run_id): Path<i64>,
    Query(q): Query<FindingsQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<FindingsPage>> {
    let limit = q.limit.unwrap_or(200).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0).max(0);
    let like_q = q.q.as_ref().map(|v| format!("%{v}%"));

    let (total,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        SELECT COUNT(*) FROM VALIDATION_FINDING
        WHERE run_id = $1
          AND ($2 IS NULL OR severity = $2)
          AND ($3 IS NULL OR schema_id = $3)
          AND ($4 IS NULL OR source_column = $4)
          AND ($5 IS NULL OR target_column = $5)
          AND ($6 IS NULL OR rule_name = $6)
          AND ($7 IS NULL OR message LIKE $7)
        "#,
    )
    .bind(run_id)
    .bind(&q.severity)
    .bind(q.schema_id)
    .bind(&q.source_column)
    .bind(&q.target_column)
    .bind(&q.rule_name)
    .bind(&like_q)
    .fetch_one(&state.pool)
    .await?;

    let findings: Vec<FindingRow> = sqlx::query_as::<_, FindingRow>(
        r#"
        SELECT * FROM VALIDATION_FINDING
        WHERE run_id = $1
          AND ($2 IS NULL OR severity = $2)
          AND ($3 IS NULL OR schema_id = $3)
          AND ($4 IS NULL OR source_column = $4)
          AND ($5 IS NULL OR target_column = $5)
          AND ($6 IS NULL OR rule_name = $6)
          AND ($7 IS NULL OR message LIKE $7)
        ORDER BY severity DESC, source_row_number
        LIMIT $8 OFFSET $9
        "#,
    )
    .bind(run_id)
    .bind(&q.severity)
    .bind(q.schema_id)
    .bind(&q.source_column)
    .bind(&q.target_column)
    .bind(&q.rule_name)
    .bind(&like_q)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(FindingsPage { total, findings }))
}

async fn run_findings_csv(
    State(state): State<AppState>,
    Path(run_id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<impl IntoResponse> {
    let findings: Vec<FindingRow> = sqlx::query_as::<_, FindingRow>(
        "SELECT * FROM VALIDATION_FINDING WHERE run_id = $1 ORDER BY severity DESC, source_row_number",
    )
    .bind(run_id)
    .fetch_all(&state.pool)
    .await?;

    let mut wtr = csv::Writer::from_writer(Vec::<u8>::new());
    wtr.write_record([
        "finding_id",
        "feed_id",
        "source_row_number",
        "schema_id",
        "source_column",
        "target_column",
        "rule_name",
        "severity",
        "message",
    ])
    .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;

    for f in findings {
        wtr.write_record([
            f.finding_id.to_string(),
            f.feed_id,
            f.source_row_number.map(|n| n.to_string()).unwrap_or_default(),
            f.schema_id.map(|n| n.to_string()).unwrap_or_default(),
            f.source_column.unwrap_or_default(),
            f.target_column.unwrap_or_default(),
            f.rule_name,
            f.severity,
            f.message,
        ])
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))?;
    }

    let bytes = wtr
        .into_inner()
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e.to_string())))?;

    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "text/csv".parse().unwrap());
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"validation-run-{run_id}.csv\"")
            .parse()
            .unwrap(),
    );
    Ok((StatusCode::OK, headers, bytes))
}
