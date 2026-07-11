use anyhow::Result;
use rand::distributions::Alphanumeric;
use rand::Rng;
use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub database_url: String,
    pub bind_addr: String,
    pub jwt_secret: String,
    pub jwt_ttl_seconds: i64,
    pub max_failed_attempts: i32,
    pub lockout_minutes: i64,
    pub bootstrap_admin_username: String,
    pub bootstrap_admin_password: String,
    pub bootstrap_admin_email: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let database_url = env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://data/market_risk.db?mode=rwc".to_string());

        let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());

        let jwt_secret = match env::var("JWT_SECRET") {
            Ok(v) if !v.is_empty() => v,
            _ => {
                let generated: String = rand::thread_rng()
                    .sample_iter(&Alphanumeric)
                    .take(64)
                    .map(char::from)
                    .collect();
                tracing::warn!(
                    "JWT_SECRET not set — generated an ephemeral secret. Sessions will not survive a restart."
                );
                generated
            }
        };

        let jwt_ttl_seconds: i64 = env::var("JWT_TTL_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60 * 60 * 8); // 8h default

        let max_failed_attempts: i32 = env::var("MAX_FAILED_ATTEMPTS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(5);

        let lockout_minutes: i64 = env::var("LOCKOUT_MINUTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(15);

        let bootstrap_admin_username =
            env::var("BOOTSTRAP_ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
        let bootstrap_admin_password =
            env::var("BOOTSTRAP_ADMIN_PASSWORD").unwrap_or_else(|_| "admin123".to_string());
        let bootstrap_admin_email = env::var("BOOTSTRAP_ADMIN_EMAIL")
            .unwrap_or_else(|_| "admin@local".to_string());

        Ok(Self {
            database_url,
            bind_addr,
            jwt_secret,
            jwt_ttl_seconds,
            max_failed_attempts,
            lockout_minutes,
            bootstrap_admin_username,
            bootstrap_admin_password,
            bootstrap_admin_email,
        })
    }
}
