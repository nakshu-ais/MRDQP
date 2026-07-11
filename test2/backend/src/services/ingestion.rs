use crate::error::{AppError, AppResult};
use crate::models::feed_type_config::FeedTypeConfig;
use crate::models::feed_upload::FeedUpload;
use crate::services::{csv_parser, file_storage};
use crate::state::AppState;
use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct StageRequest {
    pub source_system: String,
    pub feed_type: String,
    pub business_date: String,
    pub source_file_name: String,
    pub comments: Option<String>,
    pub explicit_feed_id: Option<String>,
    pub parent_feed_id: Option<String>,
    pub bytes: Vec<u8>,
    pub uploaded_by: String,
}

pub struct StageResult {
    pub feed: FeedUpload,
    pub parsed_record_count: i64,
    pub headers: Vec<String>,
}

/// Stage a file: dup checks + storage + FEED_UPLOAD + STAGING_RECORD + audit, in one transaction.
/// Shared by /api/uploads (multipart) and /api/ingestion/scan.
pub async fn stage_file(state: &AppState, req: StageRequest) -> AppResult<StageResult> {
    let cfg = lookup_feed_type_config(state, &req.source_system, &req.feed_type).await?;

    if let Some(max) = cfg.max_file_size_bytes {
        if (req.bytes.len() as i64) > max {
            return Err(AppError::BadRequest(format!(
                "file size {} exceeds configured max {}",
                req.bytes.len(),
                max
            )));
        }
    }

    let checksum = file_storage::checksum_bytes(&req.bytes);
    enforce_duplicate_rules(state, &cfg, &checksum, &req.business_date).await?;

    let feed_id = match req.explicit_feed_id {
        Some(id) if !id.is_empty() => id,
        _ => format!("F-{}", Uuid::new_v4().simple()),
    };

    if let Some(pid) = &req.parent_feed_id {
        let (parent_status,): (String,) =
            sqlx::query_as::<_, (String,)>("SELECT status FROM FEED_UPLOAD WHERE feed_id = $1")
                .bind(pid)
                .fetch_optional(&state.pool)
                .await?
                .ok_or_else(|| AppError::BadRequest(format!("parent_feed_id {pid} not found")))?;
        if parent_status != "REVERTED" {
            return Err(AppError::Conflict(format!(
                "parent feed {pid} is in status {parent_status}; reload requires parent in REVERTED"
            )));
        }
    }

    let storage_root = upload_root();
    let stored =
        file_storage::store_upload(&storage_root, &feed_id, &req.source_file_name, &req.bytes)
            .await
            .map_err(AppError::Internal)?;
    let storage_path = stored.storage_path.to_string_lossy().to_string();

    let mut tx = state.pool.begin().await?;

    let (storage_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO FILE_STORAGE (storage_path, original_filename, file_size_bytes, checksum_sha256)
        VALUES ($1, $2, $3, $4)
        RETURNING file_storage_id
        "#,
    )
    .bind(&storage_path)
    .bind(&req.source_file_name)
    .bind(stored.size_bytes)
    .bind(&stored.checksum_sha256)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO FEED_UPLOAD (
            feed_id, parent_feed_id, source_system, feed_type, source_file_name, business_date,
            comments, uploaded_by, file_size_bytes, checksum_sha256, file_version,
            storage_path, file_storage_id, status
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'UPLOADED')
        "#,
    )
    .bind(&feed_id)
    .bind(&req.parent_feed_id)
    .bind(&req.source_system)
    .bind(&req.feed_type)
    .bind(&req.source_file_name)
    .bind(&req.business_date)
    .bind(&req.comments)
    .bind(&req.uploaded_by)
    .bind(stored.size_bytes)
    .bind(&stored.checksum_sha256)
    .bind(1i64)
    .bind(&storage_path)
    .bind(storage_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO FEED_STATUS_HISTORY (feed_id, to_status, changed_by) VALUES ($1, 'UPLOADED', $2)",
    )
    .bind(&feed_id)
    .bind(&req.uploaded_by)
    .execute(&mut *tx)
    .await?;

    let parsed = csv_parser::parse(&req.bytes, &cfg).map_err(AppError::Internal)?;

    if let Some(max) = cfg.max_record_count {
        if (parsed.records.len() as i64) > max {
            return Err(AppError::BadRequest(format!(
                "record count {} exceeds configured max {}",
                parsed.records.len(),
                max
            )));
        }
    }

    for row in &parsed.records {
        sqlx::query(
            r#"
            INSERT INTO STAGING_RECORD (
                feed_id, source_system, feed_type, business_date, source_file_name,
                source_row_number, raw_payload
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(&feed_id)
        .bind(&req.source_system)
        .bind(&req.feed_type)
        .bind(&req.business_date)
        .bind(&req.source_file_name)
        .bind(row.source_row_number)
        .bind(row.payload.to_string())
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "INSERT INTO FEED_AUDIT (feed_id, action, actor, details) VALUES ($1, 'UPLOAD', $2, $3)",
    )
    .bind(&feed_id)
    .bind(&req.uploaded_by)
    .bind(format!(
        r#"{{"size_bytes":{},"checksum":"{}","records":{}}}"#,
        stored.size_bytes,
        stored.checksum_sha256,
        parsed.records.len()
    ))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let feed_row: FeedUpload =
        sqlx::query_as::<_, FeedUpload>("SELECT * FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(&feed_id)
            .fetch_one(&state.pool)
            .await?;

    Ok(StageResult {
        feed: feed_row,
        parsed_record_count: parsed.records.len() as i64,
        headers: parsed.headers,
    })
}

pub async fn lookup_feed_type_config(
    state: &AppState,
    source_system: &str,
    feed_type: &str,
) -> AppResult<FeedTypeConfig> {
    let row: Option<FeedTypeConfig> = sqlx::query_as::<_, FeedTypeConfig>(
        "SELECT * FROM FEED_TYPE_CONFIG WHERE source_system = $1 AND feed_type = $2 AND active_flag = 1",
    )
    .bind(source_system)
    .bind(feed_type)
    .fetch_optional(&state.pool)
    .await?;

    row.ok_or_else(|| {
        AppError::BadRequest(format!(
            "no active FEED_TYPE_CONFIG for {source_system} / {feed_type}"
        ))
    })
}

pub async fn enforce_duplicate_rules(
    state: &AppState,
    cfg: &FeedTypeConfig,
    checksum: &str,
    business_date: &str,
) -> AppResult<()> {
    let (chk_count,): (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM FEED_UPLOAD WHERE checksum_sha256 = $1 AND status <> 'REVERTED'",
    )
    .bind(checksum)
    .fetch_one(&state.pool)
    .await?;
    if chk_count > 0 {
        return Err(AppError::Conflict(
            "a file with this checksum has already been uploaded".into(),
        ));
    }

    if cfg.duplicate_load_mode == "STRICT" {
        let (active,): (i64,) = sqlx::query_as::<_, (i64,)>(
            r#"
            SELECT COUNT(*) FROM FEED_UPLOAD
            WHERE source_system = $1 AND feed_type = $2 AND business_date = $3
              AND status IN ('UPLOADED','VALIDATING','VALIDATED','LOADING','LOADED','CERTIFIED','CONSUMED')
            "#,
        )
        .bind(&cfg.source_system)
        .bind(&cfg.feed_type)
        .bind(business_date)
        .fetch_one(&state.pool)
        .await?;
        if active > 0 {
            return Err(AppError::Conflict(format!(
                "STRICT mode: an active load already exists for {} / {} / {}",
                cfg.source_system, cfg.feed_type, business_date
            )));
        }
    }

    Ok(())
}

pub fn upload_root() -> PathBuf {
    PathBuf::from("data/uploads")
}

// ---------- Scanner ----------

#[derive(Debug, Serialize)]
pub struct ScanReport {
    pub scanned_at: String,
    pub feeds_scanned: usize,
    pub new: Vec<ScanNew>,
    pub skipped_duplicate: Vec<ScanSkipped>,
    pub skipped_unmatched: Vec<ScanSkipped>,
    pub errors: Vec<ScanError>,
}

#[derive(Debug, Serialize)]
pub struct ScanNew {
    pub source_system: String,
    pub feed_type: String,
    pub file_name: String,
    pub feed_id: String,
    pub business_date: String,
    pub staged_rows: i64,
}

#[derive(Debug, Serialize)]
pub struct ScanSkipped {
    pub source_system: String,
    pub feed_type: String,
    pub file_name: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct ScanError {
    pub source_system: String,
    pub feed_type: String,
    pub file_name: String,
    pub error: String,
}

pub async fn scan_all_feeds(state: &AppState, actor: &str) -> AppResult<ScanReport> {
    let feeds: Vec<FeedTypeConfig> = sqlx::query_as::<_, FeedTypeConfig>(
        "SELECT * FROM FEED_TYPE_CONFIG WHERE active_flag = 1 AND drop_folder_path IS NOT NULL AND drop_folder_path <> ''",
    )
    .fetch_all(&state.pool)
    .await?;

    let mut report = ScanReport {
        scanned_at: chrono::Utc::now().to_rfc3339(),
        feeds_scanned: feeds.len(),
        new: vec![],
        skipped_duplicate: vec![],
        skipped_unmatched: vec![],
        errors: vec![],
    };

    for cfg in feeds {
        let folder = cfg.drop_folder_path.clone().unwrap();
        let dir = Path::new(&folder);
        if !dir.exists() {
            report.errors.push(ScanError {
                source_system: cfg.source_system.clone(),
                feed_type: cfg.feed_type.clone(),
                file_name: folder.clone(),
                error: "drop folder does not exist".into(),
            });
            continue;
        }
        let pattern = match cfg.naming_pattern.as_deref() {
            Some(p) if !p.is_empty() => p,
            _ => {
                report.errors.push(ScanError {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name: folder.clone(),
                    error: "no naming_pattern configured — cannot parse business_date from filename".into(),
                });
                continue;
            }
        };
        let regex = match naming_pattern_to_regex(pattern) {
            Ok(r) => r,
            Err(e) => {
                report.errors.push(ScanError {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name: pattern.to_string(),
                    error: format!("bad naming pattern: {e}"),
                });
                continue;
            }
        };

        let mut entries = match tokio::fs::read_dir(dir).await {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(ScanError {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name: folder.clone(),
                    error: format!("read_dir: {e}"),
                });
                continue;
            }
        };

        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };

            // Skip hidden files (e.g. .gitkeep, .DS_Store) silently — they're
            // never real feed files and would otherwise noise up the "unmatched" list.
            if file_name.starts_with('.') {
                continue;
            }

            let caps = match regex.captures(&file_name) {
                Some(c) => c,
                None => {
                    report.skipped_unmatched.push(ScanSkipped {
                        source_system: cfg.source_system.clone(),
                        feed_type: cfg.feed_type.clone(),
                        file_name: file_name.clone(),
                        reason: format!("filename does not match naming_pattern {pattern}"),
                    });
                    continue;
                }
            };

            let business_date = match caps.name("date") {
                Some(m) => match parse_ddmmyyyy(m.as_str()) {
                    Ok(d) => d,
                    Err(e) => {
                        report.errors.push(ScanError {
                            source_system: cfg.source_system.clone(),
                            feed_type: cfg.feed_type.clone(),
                            file_name: file_name.clone(),
                            error: format!("parsing date {}: {e}", m.as_str()),
                        });
                        continue;
                    }
                },
                None => {
                    report.errors.push(ScanError {
                        source_system: cfg.source_system.clone(),
                        feed_type: cfg.feed_type.clone(),
                        file_name: file_name.clone(),
                        error: "naming_pattern matched but did not capture a date group".into(),
                    });
                    continue;
                }
            };

            let bytes = match tokio::fs::read(&path).await {
                Ok(b) => b,
                Err(e) => {
                    report.errors.push(ScanError {
                        source_system: cfg.source_system.clone(),
                        feed_type: cfg.feed_type.clone(),
                        file_name: file_name.clone(),
                        error: format!("reading file: {e}"),
                    });
                    continue;
                }
            };

            let req = StageRequest {
                source_system: cfg.source_system.clone(),
                feed_type: cfg.feed_type.clone(),
                business_date,
                source_file_name: file_name.clone(),
                comments: Some(format!("ingested via scan at {}", chrono::Utc::now().to_rfc3339())),
                explicit_feed_id: None,
                parent_feed_id: None,
                bytes,
                uploaded_by: actor.to_string(),
            };

            match stage_file(state, req).await {
                Ok(res) => report.new.push(ScanNew {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name,
                    feed_id: res.feed.feed_id,
                    business_date: res.feed.business_date,
                    staged_rows: res.parsed_record_count,
                }),
                Err(AppError::Conflict(msg)) => report.skipped_duplicate.push(ScanSkipped {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name,
                    reason: msg,
                }),
                Err(e) => report.errors.push(ScanError {
                    source_system: cfg.source_system.clone(),
                    feed_type: cfg.feed_type.clone(),
                    file_name,
                    error: e.to_string(),
                }),
            }
        }
    }

    Ok(report)
}

/// Convert a naming pattern like `trade{DDMMYYYY}.csv` into a regex with a
/// named capture group `date`. Only `{DDMMYYYY}` is supported for now — that's
/// what the seeded feeds use.
pub fn naming_pattern_to_regex(pattern: &str) -> Result<Regex, String> {
    // Escape everything, then swap the escaped placeholder for a real capture.
    let escaped = regex::escape(pattern);
    let with_capture = escaped.replace(r"\{DDMMYYYY\}", "(?P<date>[0-9]{8})");
    let anchored = format!("^{with_capture}$");
    Regex::new(&anchored).map_err(|e| e.to_string())
}

fn parse_ddmmyyyy(s: &str) -> Result<String, String> {
    if s.len() != 8 || !s.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("expected DDMMYYYY, got {s}"));
    }
    let dd = &s[0..2];
    let mm = &s[2..4];
    let yyyy = &s[4..8];
    Ok(format!("{yyyy}-{mm}-{dd}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_matches_trade_pattern() {
        let r = naming_pattern_to_regex("trade{DDMMYYYY}.csv").unwrap();
        let c = r.captures("trade24062024.csv").unwrap();
        assert_eq!(c.name("date").unwrap().as_str(), "24062024");
        assert!(r.captures("trade.csv").is_none());
        assert!(r.captures("trade24062024.tsv").is_none());
    }

    #[test]
    fn regex_matches_wdm_pattern() {
        let r = naming_pattern_to_regex("wdmlist_{DDMMYYYY}.csv").unwrap();
        let c = r.captures("wdmlist_24062026.csv").unwrap();
        assert_eq!(c.name("date").unwrap().as_str(), "24062026");
    }

    #[test]
    fn parses_ddmmyyyy_to_iso() {
        assert_eq!(parse_ddmmyyyy("24062024").unwrap(), "2024-06-24");
        assert!(parse_ddmmyyyy("2406-24").is_err());
        assert!(parse_ddmmyyyy("2406202").is_err());
    }
}
