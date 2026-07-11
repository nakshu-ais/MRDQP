use anyhow::Result;
use sqlx::PgPool;

use crate::auth::password::hash_password;
use crate::config::AppConfig;

pub async fn bootstrap_admin(pool: &PgPool, cfg: &AppConfig) -> Result<()> {
    let (count,): (i64,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM USER_MASTER")
        .fetch_one(pool)
        .await?;

    if count > 0 {
        return Ok(());
    }

    let hash = hash_password(&cfg.bootstrap_admin_password)
        .map_err(|e| anyhow::anyhow!("hashing admin password: {e}"))?;

    let mut tx = pool.begin().await?;

    let (user_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO USER_MASTER (username, email, password_hash, display_name, created_by)
        VALUES ($1, $2, $3, $4, 'bootstrap')
        RETURNING user_id
        "#,
    )
    .bind(&cfg.bootstrap_admin_username)
    .bind(&cfg.bootstrap_admin_email)
    .bind(&hash)
    .bind("Default Administrator")
    .fetch_one(&mut *tx)
    .await?;

    let (role_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT role_id FROM ROLE_MASTER WHERE role_name = 'ADMINISTRATOR'",
    )
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO USER_ROLE (user_id, role_id, granted_by) VALUES ($1, $2, 'bootstrap')")
        .bind(user_id)
        .bind(role_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    tracing::warn!(
        username = %cfg.bootstrap_admin_username,
        "Bootstrapped default admin user — CHANGE THIS PASSWORD."
    );
    tracing::warn!(
        "Default admin password is '{}' (set BOOTSTRAP_ADMIN_PASSWORD env var to override before first start).",
        cfg.bootstrap_admin_password
    );

    Ok(())
}
