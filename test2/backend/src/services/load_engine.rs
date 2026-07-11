use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::BTreeMap;

use crate::models::feed_upload::FeedUpload;
use crate::services::mapping_engine::{self, MappingResult};
use crate::services::validation_engine;
use crate::services::view_builder;

#[derive(Debug, Serialize)]
pub struct LoadSchemaSummary {
    pub schema_id: i64,
    pub target_schema: String,
    pub target_table: String,
    pub view_name: String,
    pub rows_loaded: i64,
}

#[derive(Debug, Serialize)]
pub struct LoadResult {
    pub feed_id: String,
    pub status: String,
    pub schemas: Vec<LoadSchemaSummary>,
    pub total_rows: i64,
    pub duration_ms: i64,
    pub validation_run_id: Option<i64>,
}

pub async fn load(
    pool: &PgPool,
    feed: &FeedUpload,
    actor: &str,
    ignore_rule_ids: &[i64],
) -> Result<LoadResult> {
    let started = chrono::Utc::now();

    // 1. Run mapping
    let mapping: MappingResult = mapping_engine::run_for_feed(pool, feed).await?;

    // 2. Run + persist validation so the load is gated on real results
    let validation = validation_engine::run_and_persist(pool, feed, actor).await?;

    // 2b. If the caller asked to bypass specific rules, recompute pass/fail against the
    // filtered finding set. The findings themselves stay in VALIDATION_FINDING for audit —
    // we're overriding only the LOAD gate, not the record of what the rules said.
    let (effective_status, bypassed_count) = if ignore_rule_ids.is_empty() {
        (validation.overall_status.clone(), 0i64)
    } else {
        let remaining_errors = validation
            .findings
            .iter()
            .filter(|f| f.severity == "ERROR")
            .filter(|f| match f.rule_id {
                Some(rid) => !ignore_rule_ids.contains(&rid),
                None => true, // mapping-engine ERRORs have no rule_id — never bypassable
            })
            .count() as i64;
        let bypassed = validation
            .findings
            .iter()
            .filter(|f| f.severity == "ERROR")
            .filter(|f| f.rule_id.map(|rid| ignore_rule_ids.contains(&rid)).unwrap_or(false))
            .count() as i64;
        let new_status = if remaining_errors > 0 { "FAILED".to_string() } else { "PASSED".to_string() };
        (new_status, bypassed)
    };

    if effective_status == "FAILED" {
        anyhow::bail!(
            "validation FAILED ({} unbypassed errors) — load aborted (no partial loads)",
            validation.summary.error_count - bypassed_count
        );
    }

    // 2c. Write an audit trail whenever a load bypasses rules
    if bypassed_count > 0 {
        let ignored = ignore_rule_ids
            .iter()
            .map(|r| r.to_string())
            .collect::<Vec<_>>()
            .join(",");
        sqlx::query(
            "INSERT INTO FEED_AUDIT (feed_id, action, actor, details) VALUES ($1, 'FORCE_LOAD', $2, $3)",
        )
        .bind(&feed.feed_id)
        .bind(actor)
        .bind(format!(
            r#"{{"bypassed_rule_ids":[{ignored}],"bypassed_error_findings":{bypassed_count}}}"#
        ))
        .execute(pool)
        .await?;
    }

    // 3. Transition to LOADING (from whichever pre-load state we arrived from)
    let prev_status = feed.status.clone();
    sqlx::query("UPDATE FEED_UPLOAD SET status = 'LOADING' WHERE feed_id = $1")
        .bind(&feed.feed_id)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, $2, 'LOADING', $3)")
        .bind(&feed.feed_id)
        .bind(&prev_status)
        .bind(actor)
        .execute(pool)
        .await?;

    // 4. Transactionally insert every row of every target schema + lineage + record audit
    let mut tx = pool.begin().await?;
    let mut summaries: Vec<LoadSchemaSummary> = Vec::new();
    let mut total_rows: i64 = 0;

    for s in &mapping.schemas {
        // Refresh view definition (in case mappings changed since last load)
        let view = view_builder::view_name(&s.target_schema, &s.target_table);

        let mut rows_for_schema = 0i64;
        for row in &s.rows {
            let payload_str = serde_json::to_string(&row.values)?;

            let (target_record_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
                r#"
                INSERT INTO TARGET_RECORD (
                    feed_id, parent_feed_id, schema_id, target_schema, target_table,
                    source_system, feed_type, business_date, source_file_name,
                    source_row_number, primary_key_value, target_payload, upload_timestamp,
                    active_flag, record_version
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 1, 1)
                RETURNING target_record_id
                "#,
            )
            .bind(&feed.feed_id)
            .bind(&feed.parent_feed_id)
            .bind(s.schema_id)
            .bind(&s.target_schema)
            .bind(&s.target_table)
            .bind(&feed.source_system)
            .bind(&feed.feed_type)
            .bind(&feed.business_date)
            .bind(&feed.source_file_name)
            .bind(row.source_row_number)
            .bind(&row.primary_key_value)
            .bind(&payload_str)
            .bind(&feed.upload_timestamp)
            .fetch_one(&mut *tx)
            .await?;

            // Lineage row per (source_row, schema)
            let target_key = row
                .primary_key_value
                .clone()
                .unwrap_or_else(|| target_record_id.to_string());
            sqlx::query(
                r#"
                INSERT INTO DATA_LINEAGE (feed_id, source_row_number, schema_id, target_schema, target_table, target_record_key)
                VALUES ($1, $2, $3, $4, $5, $6)
                "#,
            )
            .bind(&feed.feed_id)
            .bind(row.source_row_number)
            .bind(s.schema_id)
            .bind(&s.target_schema)
            .bind(&s.target_table)
            .bind(&target_key)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO FEED_RECORD_AUDIT (
                    feed_id, schema_id, target_table, target_record_key, source_row_number,
                    action, actor, details
                ) VALUES ($1, $2, $3, $4, $5, 'INSERT', $6, $7)
                "#,
            )
            .bind(&feed.feed_id)
            .bind(s.schema_id)
            .bind(&s.target_table)
            .bind(&target_key)
            .bind(row.source_row_number)
            .bind(actor)
            .bind(format!(
                r#"{{"target_record_id":{}}}"#,
                target_record_id
            ))
            .execute(&mut *tx)
            .await?;

            rows_for_schema += 1;
        }

        total_rows += rows_for_schema;
        summaries.push(LoadSchemaSummary {
            schema_id: s.schema_id,
            target_schema: s.target_schema.clone(),
            target_table: s.target_table.clone(),
            view_name: view,
            rows_loaded: rows_for_schema,
        });
    }

    // Per spec §6.8: reload (with parent_feed_id) terminates in RELOADED, not LOADED.
    let final_status = if feed.parent_feed_id.is_some() { "RELOADED" } else { "LOADED" };
    sqlx::query("UPDATE FEED_UPLOAD SET status = $1 WHERE feed_id = $2")
        .bind(final_status)
        .bind(&feed.feed_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, 'LOADING', $2, $3)")
        .bind(&feed.feed_id)
        .bind(final_status)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO FEED_AUDIT (feed_id, action, actor, details) VALUES ($1, 'LOAD', $2, $3)")
        .bind(&feed.feed_id)
        .bind(actor)
        .bind(format!(r#"{{"total_rows":{},"schemas":{},"final_status":"{}"}}"#, total_rows, mapping.schemas.len(), final_status))
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    // 5. Refresh views to match the latest mapping config
    for s in &mapping.schemas {
        let target = TargetSchemaForView {
            schema_id: s.schema_id,
            target_schema: s.target_schema.clone(),
            target_table: s.target_table.clone(),
        };
        view_builder::refresh_view(pool, &as_target_schema_config(&target)).await?;
    }

    Ok(LoadResult {
        feed_id: feed.feed_id.clone(),
        status: final_status.to_string(),
        schemas: summaries,
        total_rows,
        duration_ms: (chrono::Utc::now() - started).num_milliseconds(),
        validation_run_id: validation.run_id,
    })
}

pub async fn certify(pool: &PgPool, feed_id: &str, actor: &str) -> Result<()> {
    transition_status(pool, feed_id, &["LOADED"], "CERTIFIED", actor).await
}

pub async fn consume(pool: &PgPool, feed_id: &str, actor: &str) -> Result<()> {
    transition_status(pool, feed_id, &["LOADED", "CERTIFIED"], "CONSUMED", actor).await
}

async fn transition_status(
    pool: &PgPool,
    feed_id: &str,
    from_allowed: &[&str],
    to: &str,
    actor: &str,
) -> Result<()> {
    let (current,): (String,) =
        sqlx::query_as::<_, (String,)>("SELECT status FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(feed_id)
            .fetch_one(pool)
            .await?;

    if !from_allowed.contains(&current.as_str()) {
        anyhow::bail!(
            "cannot transition feed in status {} to {}; allowed-from {:?}",
            current,
            to,
            from_allowed
        );
    }

    sqlx::query("UPDATE FEED_UPLOAD SET status = $1 WHERE feed_id = $2")
        .bind(to)
        .bind(feed_id)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, $2, $3, $4)")
        .bind(feed_id)
        .bind(&current)
        .bind(to)
        .bind(actor)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO FEED_AUDIT (feed_id, action, actor) VALUES ($1, $2, $3)")
        .bind(feed_id)
        .bind(to)
        .bind(actor)
        .execute(pool)
        .await?;

    Ok(())
}

struct TargetSchemaForView {
    schema_id: i64,
    target_schema: String,
    target_table: String,
}

fn as_target_schema_config(s: &TargetSchemaForView) -> crate::models::target_schema_config::TargetSchemaConfig {
    crate::models::target_schema_config::TargetSchemaConfig {
        schema_id: s.schema_id,
        source_system: String::new(),
        feed_type: String::new(),
        target_schema: s.target_schema.clone(),
        target_table: s.target_table.clone(),
        load_sequence: 0,
        active_flag: 1,
        effective_date: String::new(),
        expiry_date: None,
        created_at: String::new(),
        created_by: None,
        is_staging: 0,
    }
}

#[allow(dead_code)]
fn keep_unused_imports(_: BTreeMap<String, Value>) {}
