use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::auth::middleware::{hash_api_key, AuthenticatedUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/apikeys", get(list).post(generate))
        .route("/apikeys/{key_id}", axum::routing::delete(revoke))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ApiKeyRow {
    pub key_id: i64,
    pub user_id: i64,
    pub username: String,
    pub name: String,
    pub key_prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub revoked: i64,
}

/// Own keys for everyone; admins see all keys.
async fn list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<ApiKeyRow>>> {
    let rows: Vec<ApiKeyRow> = if user.has_role("ADMINISTRATOR") {
        sqlx::query_as::<_, ApiKeyRow>(
            r#"SELECT k.key_id, k.user_id, u.username, k.name, k.key_prefix, k.created_at, k.last_used_at, k.revoked
               FROM API_KEY k JOIN USER_MASTER u ON u.user_id = k.user_id
               ORDER BY k.created_at DESC"#,
        )
        .fetch_all(&state.pool)
        .await?
    } else {
        sqlx::query_as::<_, ApiKeyRow>(
            r#"SELECT k.key_id, k.user_id, u.username, k.name, k.key_prefix, k.created_at, k.last_used_at, k.revoked
               FROM API_KEY k JOIN USER_MASTER u ON u.user_id = k.user_id
               WHERE k.user_id = $1
               ORDER BY k.created_at DESC"#,
        )
        .bind(user.0.sub)
        .fetch_all(&state.pool)
        .await?
    };
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct GenerateBody {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct GeneratedKey {
    pub key_id: i64,
    pub name: String,
    /// Full key — returned ONCE, never stored or retrievable again.
    pub api_key: String,
    pub key_prefix: String,
}

async fn generate(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<GenerateBody>,
) -> AppResult<Json<GeneratedKey>> {
    if body.name.trim().is_empty() {
        return Err(AppError::BadRequest("key name is required".into()));
    }

    // 32 random bytes → 64 hex chars, prefixed so keys are recognizable in logs/headers.
    let raw_bytes: [u8; 32] = rand::thread_rng().gen();
    let api_key = format!("mrk_{}", hex::encode(raw_bytes));
    let key_prefix: String = api_key.chars().take(12).collect();
    let key_hash = hash_api_key(&api_key);

    let (key_id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"INSERT INTO API_KEY (user_id, name, key_prefix, key_hash)
           VALUES ($1, $2, $3, $4) RETURNING key_id"#,
    )
    .bind(user.0.sub)
    .bind(body.name.trim())
    .bind(&key_prefix)
    .bind(&key_hash)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(GeneratedKey {
        key_id,
        name: body.name.trim().to_string(),
        api_key,
        key_prefix,
    }))
}

/// Revoke — owner or admin.
async fn revoke(
    State(state): State<AppState>,
    Path(key_id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    let result = if user.has_role("ADMINISTRATOR") {
        sqlx::query("UPDATE API_KEY SET revoked = 1 WHERE key_id = $1")
            .bind(key_id)
            .execute(&state.pool)
            .await?
    } else {
        sqlx::query("UPDATE API_KEY SET revoked = 1 WHERE key_id = $1 AND user_id = $2")
            .bind(key_id)
            .bind(user.0.sub)
            .execute(&state.pool)
            .await?
    };
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
