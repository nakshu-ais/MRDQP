use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use sqlx::PgPool;

use crate::auth::jwt::issue_token;
use crate::auth::middleware::AuthenticatedUser;
use crate::auth::password::verify_password;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct UserOut {
    pub user_id: i64,
    pub username: String,
    pub email: String,
    pub display_name: Option<String>,
    pub roles: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub expires_at: String,
    pub user: UserOut,
}

#[derive(Debug, FromRow)]
struct UserRow {
    user_id: i64,
    username: String,
    email: String,
    display_name: Option<String>,
    password_hash: String,
    is_active: i64,
    #[allow(dead_code)] // SELECT * mapping requires the field
    failed_attempts: i64,
    locked_until: Option<String>,
}

#[derive(Debug, FromRow)]
struct UserProfileRow {
    user_id: i64,
    username: String,
    email: String,
    display_name: Option<String>,
}

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    if req.username.is_empty() || req.password.is_empty() {
        return Err(AppError::BadRequest("username and password are required".into()));
    }

    let row: Option<UserRow> = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT user_id, username, email, display_name, password_hash,
               is_active, failed_attempts, locked_until
        FROM USER_MASTER
        WHERE username = $1
        "#,
    )
    .bind(&req.username)
    .fetch_optional(&state.pool)
    .await?;

    let row = row.ok_or(AppError::InvalidCredentials)?;

    if row.is_active == 0 {
        return Err(AppError::AccountInactive);
    }

    if let Some(until) = row.locked_until.as_deref() {
        if let Ok(until_dt) = chrono::DateTime::parse_from_rfc3339(until) {
            if until_dt.with_timezone(&Utc) > Utc::now() {
                return Err(AppError::AccountLocked(until.to_string()));
            }
        }
    }

    let ok = verify_password(&req.password, &row.password_hash)?;
    if !ok {
        increment_failed_attempts(&state.pool, row.user_id, &state).await?;
        return Err(AppError::InvalidCredentials);
    }

    let roles = load_roles(&state.pool, row.user_id).await?;

    let now = Utc::now();
    let exp = now + Duration::seconds(state.config.jwt_ttl_seconds);
    let token = issue_token(
        &state.config.jwt_secret,
        row.user_id,
        &row.username,
        &roles,
        state.config.jwt_ttl_seconds,
    )?;

    sqlx::query(
        "UPDATE USER_MASTER SET failed_attempts = 0, locked_until = NULL, last_login_at = $1 WHERE user_id = $2",
    )
    .bind(now.to_rfc3339())
    .bind(row.user_id)
    .execute(&state.pool)
    .await?;

    Ok(Json(LoginResponse {
        token,
        expires_at: exp.to_rfc3339(),
        user: UserOut {
            user_id: row.user_id,
            username: row.username,
            email: row.email,
            display_name: row.display_name,
            roles,
        },
    }))
}

pub async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

pub async fn me(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<UserOut>> {
    let row: Option<UserProfileRow> = sqlx::query_as::<_, UserProfileRow>(
        r#"
        SELECT user_id, username, email, display_name
        FROM USER_MASTER
        WHERE user_id = $1
        "#,
    )
    .bind(user.0.sub)
    .fetch_optional(&state.pool)
    .await?;

    let row = row.ok_or(AppError::NotFound)?;

    Ok(Json(UserOut {
        user_id: row.user_id,
        username: row.username,
        email: row.email,
        display_name: row.display_name,
        roles: user.0.roles,
    }))
}

async fn load_roles(pool: &PgPool, user_id: i64) -> AppResult<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as::<_, (String,)>(
        r#"
        SELECT r.role_name
        FROM USER_ROLE ur
        JOIN ROLE_MASTER r ON r.role_id = ur.role_id
        WHERE ur.user_id = $1
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(|r| r.0).collect())
}

async fn increment_failed_attempts(
    pool: &PgPool,
    user_id: i64,
    state: &AppState,
) -> AppResult<()> {
    let current: (i64,) = sqlx::query_as::<_, (i64,)>(
        "SELECT failed_attempts FROM USER_MASTER WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let new_attempts = current.0 + 1;
    let lock: Option<String> = if new_attempts >= state.config.max_failed_attempts as i64 {
        let until = Utc::now() + Duration::minutes(state.config.lockout_minutes);
        Some(until.to_rfc3339())
    } else {
        None
    };

    sqlx::query("UPDATE USER_MASTER SET failed_attempts = $1, locked_until = $2 WHERE user_id = $3")
        .bind(new_attempts)
        .bind(lock)
        .bind(user_id)
        .execute(pool)
        .await?;

    Ok(())
}
