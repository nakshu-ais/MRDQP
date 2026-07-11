use anyhow::{anyhow, Result};
use sqlx::PgPool;

pub async fn revert(pool: &PgPool, feed_id: &str, reason: &str, actor: &str) -> Result<i64> {
    if reason.trim().is_empty() {
        return Err(anyhow!("revert reason is required"));
    }

    let (current_status,): (String,) =
        sqlx::query_as::<_, (String,)>("SELECT status FROM FEED_UPLOAD WHERE feed_id = $1")
            .bind(feed_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| anyhow!("feed not found"))?;

    if !matches!(current_status.as_str(), "LOADED" | "CERTIFIED" | "CONSUMED" | "RELOADED") {
        return Err(anyhow!(
            "feed status {current_status} cannot be reverted (allowed: LOADED/CERTIFIED/CONSUMED/RELOADED)"
        ));
    }

    let (already,): (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM REVERT_HISTORY WHERE feed_id = $1 AND reverted_flag = 1",
    )
    .bind(feed_id)
    .fetch_one(pool)
    .await?;
    if already > 0 {
        return Err(anyhow!("feed already reverted"));
    }

    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE FEED_UPLOAD SET status = 'REVERTING' WHERE feed_id = $1")
        .bind(feed_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by, notes) VALUES ($1, $2, 'REVERTING', $3, $4)")
        .bind(feed_id)
        .bind(&current_status)
        .bind(actor)
        .bind(reason)
        .execute(&mut *tx)
        .await?;

    // Soft-revert every target record produced by this feed
    let now = chrono::Utc::now().to_rfc3339();
    let result = sqlx::query(
        r#"
        UPDATE TARGET_RECORD
        SET active_flag = 0, reverted_flag = 1, reverted_at = $1, reverted_by = $2
        WHERE feed_id = $3 AND active_flag = 1
        "#,
    )
    .bind(&now)
    .bind(actor)
    .bind(feed_id)
    .execute(&mut *tx)
    .await?;
    let reverted_rows = result.rows_affected() as i64;

    // Record audit
    let (revert_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO REVERT_HISTORY (feed_id, reverted_by, revert_reason, reverted_flag)
        VALUES ($1, $2, $3, 1)
        RETURNING revert_id
        "#,
    )
    .bind(feed_id)
    .bind(actor)
    .bind(reason)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO FEED_RECORD_AUDIT (feed_id, action, actor, details)
        VALUES ($1, 'REVERT', $2, $3)
        "#,
    )
    .bind(feed_id)
    .bind(actor)
    .bind(format!(
        r#"{{"revert_id":{},"records_reverted":{},"reason":{:?}}}"#,
        revert_id, reverted_rows, reason
    ))
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE FEED_UPLOAD SET status = 'REVERTED' WHERE feed_id = $1")
        .bind(feed_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO FEED_STATUS_HISTORY (feed_id, from_status, to_status, changed_by) VALUES ($1, 'REVERTING', 'REVERTED', $2)")
        .bind(feed_id)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO FEED_AUDIT (feed_id, action, actor, details) VALUES ($1, 'REVERT', $2, $3)")
        .bind(feed_id)
        .bind(actor)
        .bind(format!(r#"{{"revert_id":{},"reason":{:?}}}"#, revert_id, reason))
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(reverted_rows)
}
