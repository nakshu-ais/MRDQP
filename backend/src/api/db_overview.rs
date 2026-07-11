use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::AppResult;
use crate::services::view_builder;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/db/overview", get(overview))
}

#[derive(Debug, Serialize)]
pub struct SchemaEntry {
    pub target_schema: String,
    pub tables: Vec<TableEntry>,
}

#[derive(Debug, Serialize)]
pub struct TableEntry {
    pub schema_id: i64,
    pub source_system: String,
    pub feed_type: String,
    pub target_table: String,
    pub view_name: String,
    pub active_flag: i64,
    pub is_staging: i64,
    pub columns: Vec<ColumnEntry>,
    pub primary_key: Vec<String>,
    pub candidate_keys: Vec<CandidateKey>,
    pub active_rows: i64,
    pub reverted_rows: i64,
    pub total_rows: i64,
}

#[derive(Debug, Serialize)]
pub struct ColumnEntry {
    pub name: String,
    pub data_type: String,
    pub mandatory: bool,
    pub source_column: String,
    pub transformation_rule: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CandidateKey {
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct OverviewResponse {
    pub schemas: Vec<SchemaEntry>,
    pub totals: OverviewTotals,
}

#[derive(Debug, Serialize)]
pub struct OverviewTotals {
    pub schema_count: usize,
    pub table_count: usize,
    pub active_target_rows: i64,
    pub reverted_target_rows: i64,
    pub lineage_rows: i64,
    pub staging_rows: i64,
}

async fn overview(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<OverviewResponse>> {
    // 1) All active target-schema configs
    let cfgs: Vec<TargetSchemaRow> = sqlx::query_as::<_, TargetSchemaRow>(
        r#"
        SELECT schema_id, source_system, feed_type, target_schema, target_table, active_flag, is_staging
        FROM TARGET_SCHEMA_CONFIG
        ORDER BY is_staging DESC, target_schema, target_table
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    // 2) Group by schema, collect column + key + row-count per table
    let mut by_schema: std::collections::BTreeMap<String, Vec<TableEntry>> =
        std::collections::BTreeMap::new();

    for c in cfgs {
        let columns: Vec<ColumnEntry> = sqlx::query_as::<_, ColumnRow>(
            r#"
            SELECT target_column, data_type, mandatory_flag, source_column, transformation_rule
            FROM FIELD_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY mapping_id
            "#,
        )
        .bind(c.schema_id)
        .fetch_all(&state.pool)
        .await?
        .into_iter()
        .map(|r| ColumnEntry {
            name: r.target_column,
            data_type: r.data_type,
            mandatory: r.mandatory_flag != 0,
            source_column: r.source_column,
            transformation_rule: r.transformation_rule,
        })
        .collect();

        // Keys: primary + candidate, sorted by key_sequence within each name
        let keys: Vec<KeyRow> = sqlx::query_as::<_, KeyRow>(
            r#"
            SELECT key_type, key_name, column_name, key_sequence
            FROM KEY_MAPPING_CONFIG
            WHERE schema_id = $1 AND active_flag = 1
            ORDER BY key_type, key_name, key_sequence
            "#,
        )
        .bind(c.schema_id)
        .fetch_all(&state.pool)
        .await?;

        let mut primary_key: Vec<String> = vec![];
        let mut candidates_map: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for k in keys {
            if k.key_type == "PRIMARY" {
                primary_key.push(k.column_name);
            } else {
                candidates_map.entry(k.key_name).or_default().push(k.column_name);
            }
        }
        let candidate_keys: Vec<CandidateKey> = candidates_map
            .into_iter()
            .map(|(name, columns)| CandidateKey { name, columns })
            .collect();

        // Row counts from TARGET_RECORD
        let (total, active, reverted): (i64, i64, i64) = sqlx::query_as::<_, (i64, i64, i64)>(
            r#"
            SELECT
                COALESCE(SUM(1), 0),
                COALESCE(SUM(CASE WHEN active_flag = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN reverted_flag = 1 THEN 1 ELSE 0 END), 0)
            FROM TARGET_RECORD
            WHERE schema_id = $1
            "#,
        )
        .bind(c.schema_id)
        .fetch_one(&state.pool)
        .await?;

        let entry = TableEntry {
            schema_id: c.schema_id,
            source_system: c.source_system,
            feed_type: c.feed_type,
            target_table: c.target_table.clone(),
            view_name: view_builder::view_name(&c.target_schema, &c.target_table),
            active_flag: c.active_flag,
            is_staging: c.is_staging,
            columns,
            primary_key,
            candidate_keys,
            active_rows: active,
            reverted_rows: reverted,
            total_rows: total,
        };

        by_schema.entry(c.target_schema).or_default().push(entry);
    }

    let schemas: Vec<SchemaEntry> = by_schema
        .into_iter()
        .map(|(target_schema, tables)| SchemaEntry { target_schema, tables })
        .collect();

    // 3) Totals
    let table_count: usize = schemas.iter().map(|s| s.tables.len()).sum();
    let (staging,): (i64,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM STAGING_RECORD")
        .fetch_one(&state.pool)
        .await?;
    let (lineage,): (i64,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM DATA_LINEAGE")
        .fetch_one(&state.pool)
        .await?;
    let (active_targets, reverted_targets): (i64, i64) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COALESCE(SUM(CASE WHEN active_flag=1 THEN 1 ELSE 0 END),0),
                COALESCE(SUM(CASE WHEN reverted_flag=1 THEN 1 ELSE 0 END),0)
         FROM TARGET_RECORD",
    )
    .fetch_one(&state.pool)
    .await?;

    let schema_count = schemas.len();
    Ok(Json(OverviewResponse {
        schemas,
        totals: OverviewTotals {
            schema_count,
            table_count,
            active_target_rows: active_targets,
            reverted_target_rows: reverted_targets,
            lineage_rows: lineage,
            staging_rows: staging,
        },
    }))
}

#[derive(sqlx::FromRow)]
struct TargetSchemaRow {
    schema_id: i64,
    source_system: String,
    feed_type: String,
    target_schema: String,
    target_table: String,
    active_flag: i64,
    is_staging: i64,
}

#[derive(sqlx::FromRow)]
struct ColumnRow {
    target_column: String,
    data_type: String,
    mandatory_flag: i64,
    source_column: String,
    transformation_rule: Option<String>,
}

#[derive(sqlx::FromRow)]
struct KeyRow {
    key_type: String,
    key_name: String,
    column_name: String,
    #[allow(dead_code)]
    key_sequence: i64,
}
