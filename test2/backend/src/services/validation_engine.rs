use anyhow::Result;
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashMap;

use crate::models::feed_upload::FeedUpload;
use crate::models::validation_rule_config::ValidationRuleConfig;
use crate::services::mapping_engine::{self, MappingResult, SchemaMapping};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ValidationFinding {
    pub source_row_number: Option<i64>,
    pub schema_id: Option<i64>,
    pub source_column: Option<String>,
    pub target_column: Option<String>,
    pub rule_id: Option<i64>,
    pub rule_name: String,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ValidationSummary {
    pub total_records: i64,
    pub passed_records: i64,
    pub failed_records: i64,
    pub warning_records: i64,
    pub error_count: i64,
    pub warning_count: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ValidationResult {
    pub run_id: Option<i64>,
    pub feed_id: String,
    pub started_at: String,
    pub completed_at: String,
    pub duration_ms: i64,
    pub overall_status: String, // PASSED / WARNING / FAILED
    pub summary: ValidationSummary,
    pub findings: Vec<ValidationFinding>,
}

pub async fn run(pool: &PgPool, feed: &FeedUpload, mapping: &MappingResult) -> Result<ValidationResult> {
    let started = Utc::now();
    let rules: Vec<ValidationRuleConfig> = sqlx::query_as::<_, ValidationRuleConfig>(
        r#"
        SELECT * FROM VALIDATION_RULE_CONFIG
        WHERE source_system = $1 AND feed_type = $2 AND active_flag = 1
        ORDER BY rule_id
        "#,
    )
    .bind(&feed.source_system)
    .bind(&feed.feed_type)
    .fetch_all(pool)
    .await?;

    let mut findings: Vec<ValidationFinding> = Vec::new();

    // 1) Mapping-engine errors (mandatory missing, coerce failures) get folded in as ERRORs
    for s in &mapping.schemas {
        for row in &s.rows {
            for me in &row.errors {
                findings.push(ValidationFinding {
                    source_row_number: Some(row.source_row_number),
                    schema_id: Some(s.schema_id),
                    source_column: me.source_column.clone(),
                    target_column: me.target_column.clone(),
                    rule_id: None,
                    rule_name: "mapping_engine".into(),
                    severity: "ERROR".into(),
                    message: me.message.clone(),
                });
            }
        }
    }

    // 2) Configured rules
    let total_records = mapping
        .schemas
        .first()
        .map(|s| s.rows.len() as i64)
        .unwrap_or(0);

    for rule in &rules {
        let params: Value = rule
            .parameters
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);

        match rule.scope.as_str() {
            "COUNT" => apply_count_rule(rule, &params, total_records, &mut findings),
            "DATA_QUALITY" => apply_data_quality_rule(rule, &params, mapping, &mut findings),
            "STRUCTURAL" => apply_structural_rule(rule, &params, mapping, &mut findings),
            other => {
                tracing::warn!(scope = other, "validation rule scope not implemented");
            }
        }
    }

    let completed = Utc::now();
    let duration_ms = (completed - started).num_milliseconds();

    let error_count = findings.iter().filter(|f| f.severity == "ERROR").count() as i64;
    let warning_count = findings.iter().filter(|f| f.severity == "WARNING").count() as i64;

    // Per-row pass/fail
    let mut error_rows = std::collections::HashSet::new();
    let mut warning_rows = std::collections::HashSet::new();
    for f in &findings {
        if let Some(rn) = f.source_row_number {
            if f.severity == "ERROR" {
                error_rows.insert(rn);
            } else {
                warning_rows.insert(rn);
            }
        }
    }
    let failed_records = error_rows.len() as i64;
    let warning_records = warning_rows.difference(&error_rows).count() as i64;
    let passed_records = (total_records - failed_records - warning_records).max(0);

    let overall_status = if error_count > 0 {
        "FAILED"
    } else if warning_count > 0 {
        "WARNING"
    } else {
        "PASSED"
    };

    Ok(ValidationResult {
        run_id: None,
        feed_id: feed.feed_id.clone(),
        started_at: started.to_rfc3339(),
        completed_at: completed.to_rfc3339(),
        duration_ms,
        overall_status: overall_status.to_string(),
        summary: ValidationSummary {
            total_records,
            passed_records,
            failed_records,
            warning_records,
            error_count,
            warning_count,
        },
        findings,
    })
}

pub async fn run_and_persist(
    pool: &PgPool,
    feed: &FeedUpload,
    executed_by: &str,
) -> Result<ValidationResult> {
    let mapping = mapping_engine::run_for_feed(pool, feed).await?;
    let mut result = run(pool, feed, &mapping).await?;

    let (run_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO VALIDATION_RUN (
            feed_id, started_at, completed_at, duration_ms, overall_status,
            total_records, passed_records, failed_records, warning_records,
            error_count, warning_count, executed_by
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING run_id
        "#,
    )
    .bind(&feed.feed_id)
    .bind(&result.started_at)
    .bind(&result.completed_at)
    .bind(result.duration_ms)
    .bind(&result.overall_status)
    .bind(result.summary.total_records)
    .bind(result.summary.passed_records)
    .bind(result.summary.failed_records)
    .bind(result.summary.warning_records)
    .bind(result.summary.error_count)
    .bind(result.summary.warning_count)
    .bind(executed_by)
    .fetch_one(pool)
    .await?;
    result.run_id = Some(run_id);

    // Bulk insert findings — cap to 50k to keep DB sane
    let cap = 50_000;
    for f in result.findings.iter().take(cap) {
        sqlx::query(
            r#"
            INSERT INTO VALIDATION_FINDING (
                run_id, feed_id, source_row_number, schema_id,
                source_column, target_column, rule_id, rule_name, severity, message
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
        )
        .bind(run_id)
        .bind(&feed.feed_id)
        .bind(f.source_row_number)
        .bind(f.schema_id)
        .bind(&f.source_column)
        .bind(&f.target_column)
        .bind(f.rule_id)
        .bind(&f.rule_name)
        .bind(&f.severity)
        .bind(&f.message)
        .execute(pool)
        .await?;
    }

    // Transition status: VALIDATED if no ERROR, else VALIDATION_FAILED
    let new_status = if result.overall_status == "FAILED" {
        "VALIDATION_FAILED"
    } else {
        "VALIDATED"
    };

    sqlx::query("UPDATE FEED_UPLOAD SET status = $1 WHERE feed_id = $2")
        .bind(new_status)
        .bind(&feed.feed_id)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, $2, $3, $4)")
        .bind(&feed.feed_id)
        .bind(&feed.status)
        .bind(new_status)
        .bind(executed_by)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO FEED_AUDIT (feed_id, action, actor, details) VALUES ($1, 'VALIDATE', $2, $3)")
        .bind(&feed.feed_id)
        .bind(executed_by)
        .bind(format!(
            r#"{{"run_id":{},"status":"{}","errors":{},"warnings":{}}}"#,
            run_id, result.overall_status, result.summary.error_count, result.summary.warning_count
        ))
        .execute(pool)
        .await?;

    Ok(result)
}

fn apply_count_rule(
    rule: &ValidationRuleConfig,
    params: &Value,
    total: i64,
    findings: &mut Vec<ValidationFinding>,
) {
    match rule.rule_type.as_str() {
        "RECORD_COUNT_MIN" => {
            let min = params.get("min").and_then(|v| v.as_i64()).unwrap_or(1);
            if total < min {
                findings.push(ValidationFinding {
                    source_row_number: None,
                    schema_id: rule.schema_id,
                    source_column: None,
                    target_column: None,
                    rule_id: Some(rule.rule_id),
                    rule_name: rule.rule_name.clone(),
                    severity: rule.severity.clone(),
                    message: format!("record count {total} below required minimum {min}"),
                });
            }
        }
        "RECORD_COUNT_MAX" => {
            let max = params
                .get("max")
                .and_then(|v| v.as_i64())
                .unwrap_or(i64::MAX);
            if total > max {
                findings.push(ValidationFinding {
                    source_row_number: None,
                    schema_id: rule.schema_id,
                    source_column: None,
                    target_column: None,
                    rule_id: Some(rule.rule_id),
                    rule_name: rule.rule_name.clone(),
                    severity: rule.severity.clone(),
                    message: format!("record count {total} above max {max}"),
                });
            }
        }
        "RECORD_COUNT_EXPECTED" => {
            let expected = params.get("expected").and_then(|v| v.as_i64());
            if let Some(e) = expected {
                if total != e {
                    findings.push(ValidationFinding {
                        source_row_number: None,
                        schema_id: rule.schema_id,
                        source_column: None,
                        target_column: None,
                        rule_id: Some(rule.rule_id),
                        rule_name: rule.rule_name.clone(),
                        severity: rule.severity.clone(),
                        message: format!("record count {total} != expected {e}"),
                    });
                }
            }
        }
        _ => {}
    }
}

fn apply_structural_rule(
    rule: &ValidationRuleConfig,
    params: &Value,
    mapping: &MappingResult,
    findings: &mut Vec<ValidationFinding>,
) {
    if rule.rule_type == "MANDATORY_COLUMNS_PRESENT" {
        let cols = params
            .get("columns")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if let Some(s) = mapping.schemas.iter().find(|s| Some(s.schema_id) == rule.schema_id) {
            for c in &cols {
                if let Some(name) = c.as_str() {
                    if !s.target_columns.iter().any(|t| t == name) {
                        findings.push(ValidationFinding {
                            source_row_number: None,
                            schema_id: Some(s.schema_id),
                            source_column: None,
                            target_column: Some(name.to_string()),
                            rule_id: Some(rule.rule_id),
                            rule_name: rule.rule_name.clone(),
                            severity: rule.severity.clone(),
                            message: format!("mandatory column '{name}' missing in mapping"),
                        });
                    }
                }
            }
        }
    }
}

fn apply_data_quality_rule(
    rule: &ValidationRuleConfig,
    params: &Value,
    mapping: &MappingResult,
    findings: &mut Vec<ValidationFinding>,
) {
    let schemas: Vec<&SchemaMapping> = if let Some(sid) = rule.schema_id {
        mapping.schemas.iter().filter(|s| s.schema_id == sid).collect()
    } else {
        mapping.schemas.iter().collect()
    };

    let column = params.get("column").and_then(|v| v.as_str());

    for schema in schemas {
        match rule.rule_type.as_str() {
            "NOT_NULL" => {
                if let Some(col) = column {
                    for row in &schema.rows {
                        let v = row.values.get(col).cloned().unwrap_or(Value::Null);
                        if is_blank(&v) {
                            findings.push(make_finding(
                                rule,
                                Some(row.source_row_number),
                                Some(schema.schema_id),
                                Some(col),
                                None,
                                format!("column '{col}' is null/blank"),
                            ));
                        }
                    }
                }
            }
            "NEGATIVE" => {
                if let Some(col) = column {
                    for row in &schema.rows {
                        if let Some(n) = row.values.get(col).and_then(|v| v.as_f64()) {
                            if n < 0.0 {
                                findings.push(make_finding(
                                    rule,
                                    Some(row.source_row_number),
                                    Some(schema.schema_id),
                                    Some(col),
                                    None,
                                    format!("column '{col}' is negative ({n})"),
                                ));
                            }
                        }
                    }
                }
            }
            "RANGE" => {
                let min = params.get("min").and_then(|v| v.as_f64());
                let max = params.get("max").and_then(|v| v.as_f64());
                if let Some(col) = column {
                    for row in &schema.rows {
                        if let Some(n) = row.values.get(col).and_then(|v| v.as_f64()) {
                            if let Some(m) = min {
                                if n < m {
                                    findings.push(make_finding(
                                        rule,
                                        Some(row.source_row_number),
                                        Some(schema.schema_id),
                                        Some(col),
                                        None,
                                        format!("column '{col}' value {n} < min {m}"),
                                    ));
                                }
                            }
                            if let Some(mx) = max {
                                if n > mx {
                                    findings.push(make_finding(
                                        rule,
                                        Some(row.source_row_number),
                                        Some(schema.schema_id),
                                        Some(col),
                                        None,
                                        format!("column '{col}' value {n} > max {mx}"),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            "REGEX" => {
                let pattern = params.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
                if pattern.is_empty() {
                    continue;
                }
                let re = match Regex::new(pattern) {
                    Ok(r) => r,
                    Err(e) => {
                        findings.push(make_finding(
                            rule,
                            None,
                            Some(schema.schema_id),
                            None,
                            None,
                            format!("REGEX pattern compile failed: {e}"),
                        ));
                        continue;
                    }
                };
                if let Some(col) = column {
                    for row in &schema.rows {
                        if let Some(s) = row.values.get(col).and_then(|v| v.as_str()) {
                            if !re.is_match(s) {
                                findings.push(make_finding(
                                    rule,
                                    Some(row.source_row_number),
                                    Some(schema.schema_id),
                                    Some(col),
                                    None,
                                    format!("column '{col}' value {s:?} does not match {pattern}"),
                                ));
                            }
                        }
                    }
                }
            }
            "CROSS_FIELD" => {
                let left = params.get("left").and_then(|v| v.as_str());
                let right = params.get("right").and_then(|v| v.as_str());
                let op = params.get("op").and_then(|v| v.as_str()).unwrap_or("eq");
                if let (Some(l), Some(r)) = (left, right) {
                    for row in &schema.rows {
                        let lv = row.values.get(l).and_then(|v| v.as_f64());
                        let rv = row.values.get(r).and_then(|v| v.as_f64());
                        if let (Some(lvn), Some(rvn)) = (lv, rv) {
                            let ok = match op {
                                "eq" => lvn == rvn,
                                "ne" => lvn != rvn,
                                "lt" => lvn < rvn,
                                "lte" => lvn <= rvn,
                                "gt" => lvn > rvn,
                                "gte" => lvn >= rvn,
                                _ => true,
                            };
                            if !ok {
                                findings.push(make_finding(
                                    rule,
                                    Some(row.source_row_number),
                                    Some(schema.schema_id),
                                    Some(l),
                                    None,
                                    format!("cross-field {l}({lvn}) {op} {r}({rvn}) failed"),
                                ));
                            }
                        }
                    }
                }
            }
            "DUPLICATE_PK" => {
                let mut seen: HashMap<String, i64> = HashMap::new();
                for row in &schema.rows {
                    if let Some(pk) = &row.primary_key_value {
                        if !pk.trim().is_empty() {
                            if let Some(prev) = seen.get(pk) {
                                findings.push(make_finding(
                                    rule,
                                    Some(row.source_row_number),
                                    Some(schema.schema_id),
                                    None,
                                    None,
                                    format!(
                                        "duplicate primary key '{pk}' — this same value already appears in this file at source row {prev}. \
                                        This is an intra-file duplicate; it will NOT be resolved by reverting other feeds. \
                                        Options: fix the CSV, or force-load bypassing rule '{}' (rule id {})",
                                        rule.rule_name, rule.rule_id
                                    ),
                                ));
                            } else {
                                seen.insert(pk.clone(), row.source_row_number);
                            }
                        }
                    }
                }
            }
            "DUPLICATE_CANDIDATE" => {
                let key_name = params.get("key_name").and_then(|v| v.as_str()).unwrap_or("");
                let mut seen: HashMap<String, i64> = HashMap::new();
                for row in &schema.rows {
                    if let Some(v) = row.candidate_key_values.get(key_name) {
                        if !v.trim().is_empty() {
                            if let Some(prev) = seen.get(v) {
                                findings.push(make_finding(
                                    rule,
                                    Some(row.source_row_number),
                                    Some(schema.schema_id),
                                    None,
                                    None,
                                    format!("duplicate candidate key {key_name}='{v}' (first at row {prev})"),
                                ));
                            } else {
                                seen.insert(v.clone(), row.source_row_number);
                            }
                        }
                    }
                }
            }
            "REFERENCE_LOOKUP" => {
                // Pull reference set values once
                let ref_set = params
                    .get("reference_set")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if ref_set.is_empty() || column.is_none() {
                    continue;
                }
                let _ = (ref_set, column); // implemented below in async path via cached set on first call would be cleaner;
                // For now skip; Phase 10 hardening can wire REFERENCE_DATA caching.
            }
            _ => {}
        }
    }
}

fn make_finding(
    rule: &ValidationRuleConfig,
    row: Option<i64>,
    schema_id: Option<i64>,
    target_column: Option<&str>,
    source_column: Option<&str>,
    message: String,
) -> ValidationFinding {
    ValidationFinding {
        source_row_number: row,
        schema_id,
        source_column: source_column.map(|s| s.to_string()),
        target_column: target_column.map(|s| s.to_string()),
        rule_id: Some(rule.rule_id),
        rule_name: rule.rule_name.clone(),
        severity: rule.severity.clone(),
        message,
    }
}

fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}
