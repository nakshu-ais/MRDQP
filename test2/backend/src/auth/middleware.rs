use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use sha2::{Digest, Sha256};

use crate::auth::jwt::{decode_token, Claims};
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthenticatedUser(pub Claims);

pub fn hash_api_key(raw: &str) -> String {
    let mut h = Sha256::new();
    h.update(raw.as_bytes());
    hex::encode(h.finalize())
}

/// Resolve an API key (raw `mrk_…` string) to Claims by looking up the hash.
/// Updates last_used_at best-effort (failure is ignored — auth still succeeds).
async fn claims_from_api_key(state: &AppState, raw: &str) -> Result<Claims, AppError> {
    let hash = hash_api_key(raw);
    let row: Option<(i64, i64, String)> = sqlx::query_as::<_, (i64, i64, String)>(
        r#"
        SELECT k.key_id, u.user_id, u.username
        FROM API_KEY k
        JOIN USER_MASTER u ON u.user_id = k.user_id
        WHERE k.key_hash = $1 AND k.revoked = 0 AND u.is_active = 1
        "#,
    )
    .bind(&hash)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| AppError::Unauthorized)?;

    let (key_id, user_id, username) = row.ok_or(AppError::Unauthorized)?;

    let roles: Vec<String> = sqlx::query_scalar::<_, String>(
        r#"
        SELECT r.role_name FROM USER_ROLE ur
        JOIN ROLE_MASTER r ON r.role_id = ur.role_id
        WHERE ur.user_id = $1
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let _ = sqlx::query(
        "UPDATE API_KEY SET last_used_at = to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') WHERE key_id = $1",
    )
    .bind(key_id)
    .execute(&state.pool)
    .await;

    let now = chrono::Utc::now().timestamp();
    Ok(Claims {
        sub: user_id,
        username,
        roles,
        iat: now,
        exp: now + 60, // synthetic; API keys don't expire per-request
    })
}

impl FromRequestParts<AppState> for AuthenticatedUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // 1) X-Api-Key header
        if let Some(key) = parts
            .headers
            .get("x-api-key")
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty())
        {
            let claims = claims_from_api_key(state, key).await?;
            return Ok(AuthenticatedUser(claims));
        }

        let bearer = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "))
            .map(|s| s.to_owned())
            .ok_or(AppError::Unauthorized)?;

        // 2) API key passed as a bearer (mrk_ prefix distinguishes from JWTs)
        if bearer.starts_with("mrk_") {
            let claims = claims_from_api_key(state, &bearer).await?;
            return Ok(AuthenticatedUser(claims));
        }

        // 3) Regular JWT
        let claims = decode_token(&state.config.jwt_secret, &bearer)?;
        Ok(AuthenticatedUser(claims))
    }
}

impl AuthenticatedUser {
    pub fn has_role(&self, role: &str) -> bool {
        self.0.roles.iter().any(|r| r == role)
    }

    pub fn require_role(&self, role: &str) -> Result<(), AppError> {
        if self.has_role(role) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}
