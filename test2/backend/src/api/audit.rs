use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::AppResult;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/feeds/{feed_id}/audit", get(feed_audit))
        .route("/feeds/{feed_id}/lineage", get(feed_lineage))
        .route("/lineage/target", get(lineage_by_target))
        .route("/audit/search", get(search))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct AuditRow {
    audit_id: i64,
    feed_id: String,
    action: String,
    actor: String,
    action_at: String,
    details: Option<String>,
}

async fn feed_audit(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<AuditRow>>> {
    let rows: Vec<AuditRow> = sqlx::query_as::<_, AuditRow>(
        "SELECT * FROM FEED_AUDIT WHERE feed_id = $1 ORDER BY action_at",
    )
    .bind(&feed_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
struct LineageQuery {
    limit: Option<i64>,
    offset: Option<i64>,
    schema_id: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct LineageRow {
    lineage_id: i64,
    feed_id: String,
    source_row_number: i64,
    schema_id: i64,
    target_schema: String,
    target_table: String,
    target_record_key: String,
    loaded_at: String,
}

async fn feed_lineage(
    State(state): State<AppState>,
    Path(feed_id): Path<String>,
    Query(q): Query<LineageQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<LineageRow>>> {
    let limit = q.limit.unwrap_or(200).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0).max(0);
    let rows: Vec<LineageRow> = sqlx::query_as::<_, LineageRow>(
        r#"
        SELECT * FROM DATA_LINEAGE
        WHERE feed_id = $1 AND ($2 IS NULL OR schema_id = $2)
        ORDER BY source_row_number LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&feed_id)
    .bind(q.schema_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
struct TargetLookup {
    target_schema: String,
    target_table: String,
    target_record_key: String,
}

#[derive(Debug, Serialize)]
struct TargetTrace {
    lineage: LineageRow,
    feed: serde_json::Value,
    target_record: serde_json::Value,
    staging_row: Option<serde_json::Value>,
    validation_findings: Vec<serde_json::Value>,
}

async fn lineage_by_target(
    State(state): State<AppState>,
    Query(q): Query<TargetLookup>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<TargetTrace>>> {
    let lineages: Vec<LineageRow> = sqlx::query_as::<_, LineageRow>(
        r#"
        SELECT * FROM DATA_LINEAGE
        WHERE target_schema = $1 AND target_table = $2 AND target_record_key = $3
        ORDER BY loaded_at DESC
        "#,
    )
    .bind(&q.target_schema)
    .bind(&q.target_table)
    .bind(&q.target_record_key)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::new();
    for l in lineages {
        let feed: serde_json::Value = sqlx::query_scalar::<_, String>(
            "SELECT jsonb_build_object('feed_id', feed_id, 'source_system', source_system, 'feed_type', feed_type, 'business_date', business_date, 'source_file_name', source_file_name, 'status', status, 'uploaded_by', uploaded_by, 'upload_timestamp', upload_timestamp, 'parent_feed_id', parent_feed_id)::text FROM FEED_UPLOAD WHERE feed_id = $1",
        )
        .bind(&l.feed_id)
        .fetch_one(&state.pool)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);

        let target_record: serde_json::Value = sqlx::query_scalar::<_, String>(
            r#"
            SELECT jsonb_build_object(
                'target_record_id', target_record_id,
                'primary_key_value', primary_key_value,
                'target_payload', target_payload::jsonb,
                'active_flag', active_flag,
                'reverted_flag', reverted_flag,
                'reverted_at', reverted_at,
                'load_timestamp', load_timestamp
            )::text FROM TARGET_RECORD
            WHERE feed_id = $1 AND schema_id = $2 AND source_row_number = $3
            "#,
        )
        .bind(&l.feed_id)
        .bind(l.schema_id)
        .bind(l.source_row_number)
        .fetch_one(&state.pool)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);

        let staging_row: Option<serde_json::Value> = sqlx::query_scalar::<_, String>(
            "SELECT raw_payload FROM STAGING_RECORD WHERE feed_id = $1 AND source_row_number = $2",
        )
        .bind(&l.feed_id)
        .bind(l.source_row_number)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok());

        let findings: Vec<serde_json::Value> = sqlx::query_scalar::<_, String>(
            r#"
            SELECT jsonb_build_object(
                'severity', severity, 'rule_name', rule_name,
                'source_column', source_column, 'target_column', target_column,
                'message', message
            )::text FROM VALIDATION_FINDING
            WHERE feed_id = $1 AND source_row_number = $2
            "#,
        )
        .bind(&l.feed_id)
        .bind(l.source_row_number)
        .fetch_all(&state.pool)
        .await
        .ok()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();

        out.push(TargetTrace {
            lineage: l,
            feed,
            target_record,
            staging_row,
            validation_findings: findings,
        });
    }

    Ok(Json(out))
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    source_system: Option<String>,
    feed_type: Option<String>,
    business_date: Option<String>,
    status: Option<String>,
    isin: Option<String>,
    instrument_id: Option<String>,
    limit: Option<i64>,
}

#[derive(Debug, Serialize)]
struct SearchResult {
    feeds: Vec<serde_json::Value>,
    target_records: Vec<serde_json::Value>,
}

async fn search(
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
    _user: AuthenticatedUser,
) -> AppResult<Json<SearchResult>> {
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let like_q = q.q.as_ref().map(|s| format!("%{s}%"));
    let isin_like = q.isin.as_ref().map(|s| format!("%{s}%"));
    let inst_like = q.instrument_id.as_ref().map(|s| format!("%{s}%"));

    let feeds_json: Vec<String> = sqlx::query_scalar::<_, String>(
        r#"
        SELECT jsonb_build_object(
            'feed_id', feed_id, 'source_system', source_system, 'feed_type', feed_type,
            'source_file_name', source_file_name, 'business_date', business_date,
            'status', status, 'uploaded_by', uploaded_by, 'upload_timestamp', upload_timestamp,
            'parent_feed_id', parent_feed_id
        )::text FROM FEED_UPLOAD
        WHERE ($1 IS NULL OR source_system = $1)
          AND ($2 IS NULL OR feed_type = $2)
          AND ($3 IS NULL OR business_date = $3)
          AND ($4 IS NULL OR status = $4)
          AND ($5 IS NULL OR feed_id LIKE $5 OR source_file_name LIKE $5)
        ORDER BY upload_timestamp DESC LIMIT $6
        "#,
    )
    .bind(&q.source_system)
    .bind(&q.feed_type)
    .bind(&q.business_date)
    .bind(&q.status)
    .bind(&like_q)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let feeds: Vec<serde_json::Value> = feeds_json
        .into_iter()
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();

    let target_records_json: Vec<serde_json::Value> = sqlx::query_scalar::<_, serde_json::Value>(
        r#"
        SELECT jsonb_build_object(
            'target_record_id', target_record_id, 'feed_id', feed_id,
            'target_schema', target_schema, 'target_table', target_table,
            'primary_key_value', primary_key_value,
            'business_date', business_date, 'source_row_number', source_row_number,
            'active_flag', active_flag, 'reverted_flag', reverted_flag,
            'payload', target_payload::jsonb
        ) FROM TARGET_RECORD
        WHERE active_flag = 1
          AND ($1::text IS NULL OR (target_payload::jsonb ->> 'isin') LIKE $1)
          AND ($2::text IS NULL OR (target_payload::jsonb ->> 'instrument_id') LIKE $2
                                 OR (target_payload::jsonb ->> 'security') LIKE $2)
        LIMIT $3
        "#,
    )
    .bind(&isin_like)
    .bind(&inst_like)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    let target_records: Vec<serde_json::Value> = target_records_json;

    Ok(Json(SearchResult { feeds, target_records }))
}
