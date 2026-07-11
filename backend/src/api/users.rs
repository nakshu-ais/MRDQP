use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::middleware::AuthenticatedUser;
use crate::auth::password::{hash_password, verify_password};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(by_id).put(update).delete(deactivate))
        .route("/{id}/password-reset", post(password_reset))
        .route("/me/password", post(change_my_password))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct UserRow {
    user_id: i64,
    username: String,
    email: String,
    display_name: Option<String>,
    is_active: i64,
    failed_attempts: i64,
    locked_until: Option<String>,
    last_login_at: Option<String>,
    created_at: String,
}

#[derive(Debug, Serialize)]
struct UserOut {
    user_id: i64,
    username: String,
    email: String,
    display_name: Option<String>,
    is_active: bool,
    locked_until: Option<String>,
    last_login_at: Option<String>,
    created_at: String,
    roles: Vec<String>,
}

async fn enrich(state: &AppState, u: UserRow) -> AppResult<UserOut> {
    let roles: Vec<(String,)> = sqlx::query_as::<_, (String,)>(
        r#"
        SELECT r.role_name FROM USER_ROLE ur
        JOIN ROLE_MASTER r ON r.role_id = ur.role_id
        WHERE ur.user_id = $1
        "#,
    )
    .bind(u.user_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(UserOut {
        user_id: u.user_id,
        username: u.username,
        email: u.email,
        display_name: u.display_name,
        is_active: u.is_active != 0,
        locked_until: u.locked_until,
        last_login_at: u.last_login_at,
        created_at: u.created_at,
        roles: roles.into_iter().map(|(r,)| r).collect(),
    })
}

async fn list(
    State(state): State<AppState>,
    user: AuthenticatedUser,
) -> AppResult<Json<Vec<UserOut>>> {
    user.require_role("ADMINISTRATOR")?;
    let rows: Vec<UserRow> = sqlx::query_as::<_, UserRow>("SELECT * FROM USER_MASTER ORDER BY username")
        .fetch_all(&state.pool)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(enrich(&state, r).await?);
    }
    Ok(Json(out))
}

async fn by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<Json<UserOut>> {
    user.require_role("ADMINISTRATOR")?;
    let row: Option<UserRow> =
        sqlx::query_as::<_, UserRow>("SELECT * FROM USER_MASTER WHERE user_id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    let row = row.ok_or(AppError::NotFound)?;
    Ok(Json(enrich(&state, row).await?))
}

#[derive(Debug, Deserialize)]
pub struct CreateUserPayload {
    pub username: String,
    pub email: String,
    pub display_name: Option<String>,
    pub password: String,
    pub roles: Vec<String>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<CreateUserPayload>,
) -> AppResult<Json<UserOut>> {
    user.require_role("ADMINISTRATOR")?;
    enforce_password_policy(&body.password)?;
    let hash = hash_password(&body.password)?;

    let (uid,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO USER_MASTER (username, email, password_hash, display_name, created_by)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING user_id
        "#,
    )
    .bind(&body.username)
    .bind(&body.email)
    .bind(&hash)
    .bind(&body.display_name)
    .bind(&user.0.username)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            AppError::Conflict("username or email already exists".into())
        }
        _ => AppError::Sqlx(e),
    })?;

    for role_name in &body.roles {
        let role_id: Option<i64> =
            sqlx::query_scalar("SELECT role_id FROM ROLE_MASTER WHERE role_name = $1")
                .bind(role_name)
                .fetch_optional(&state.pool)
                .await?;
        let rid = role_id.ok_or_else(|| AppError::BadRequest(format!("unknown role {role_name}")))?;
        sqlx::query("INSERT INTO USER_ROLE (user_id, role_id, granted_by) VALUES ($1, $2, $3)")
            .bind(uid)
            .bind(rid)
            .bind(&user.0.username)
            .execute(&state.pool)
            .await?;
    }

    let row: UserRow = sqlx::query_as::<_, UserRow>("SELECT * FROM USER_MASTER WHERE user_id = $1")
        .bind(uid)
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(enrich(&state, row).await?))
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserPayload {
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub is_active: Option<bool>,
    pub roles: Option<Vec<String>>,
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<UpdateUserPayload>,
) -> AppResult<Json<UserOut>> {
    user.require_role("ADMINISTRATOR")?;
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE USER_MASTER SET
            email = COALESCE($1, email),
            display_name = COALESCE($2, display_name),
            is_active = COALESCE($3, is_active),
            updated_at = $4
        WHERE user_id = $5
        "#,
    )
    .bind(&body.email)
    .bind(&body.display_name)
    .bind(body.is_active.map(|b| if b { 1 } else { 0 }))
    .bind(&now)
    .bind(id)
    .execute(&state.pool)
    .await?;

    if let Some(roles) = &body.roles {
        sqlx::query("DELETE FROM USER_ROLE WHERE user_id = $1")
            .bind(id)
            .execute(&state.pool)
            .await?;
        for r in roles {
            let role_id: Option<i64> =
                sqlx::query_scalar("SELECT role_id FROM ROLE_MASTER WHERE role_name = $1")
                    .bind(r)
                    .fetch_optional(&state.pool)
                    .await?;
            let rid = role_id.ok_or_else(|| AppError::BadRequest(format!("unknown role {r}")))?;
            sqlx::query("INSERT INTO USER_ROLE (user_id, role_id, granted_by) VALUES ($1, $2, $3)")
                .bind(id)
                .bind(rid)
                .bind(&user.0.username)
                .execute(&state.pool)
                .await?;
        }
    }

    let row: Option<UserRow> = sqlx::query_as::<_, UserRow>("SELECT * FROM USER_MASTER WHERE user_id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    let row = row.ok_or(AppError::NotFound)?;
    Ok(Json(enrich(&state, row).await?))
}

async fn deactivate(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("ADMINISTRATOR")?;
    let r = sqlx::query("UPDATE USER_MASTER SET is_active = 0 WHERE user_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct PasswordResetPayload {
    pub new_password: String,
}

async fn password_reset(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
    Json(body): Json<PasswordResetPayload>,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("ADMINISTRATOR")?;
    enforce_password_policy(&body.new_password)?;
    let hash = hash_password(&body.new_password)?;
    let now = chrono::Utc::now().to_rfc3339();
    let r = sqlx::query(
        "UPDATE USER_MASTER SET password_hash = $1, password_changed_at = $2, failed_attempts = 0, locked_until = NULL WHERE user_id = $3",
    )
    .bind(&hash)
    .bind(&now)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordPayload {
    pub current_password: String,
    pub new_password: String,
}

async fn change_my_password(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<ChangePasswordPayload>,
) -> AppResult<axum::http::StatusCode> {
    enforce_password_policy(&body.new_password)?;
    let (hash,): (String,) =
        sqlx::query_as::<_, (String,)>("SELECT password_hash FROM USER_MASTER WHERE user_id = $1")
            .bind(user.0.sub)
            .fetch_one(&state.pool)
            .await?;
    if !verify_password(&body.current_password, &hash)? {
        return Err(AppError::InvalidCredentials);
    }
    let new_hash = hash_password(&body.new_password)?;
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE USER_MASTER SET password_hash = $1, password_changed_at = $2 WHERE user_id = $3",
    )
    .bind(&new_hash)
    .bind(&now)
    .bind(user.0.sub)
    .execute(&state.pool)
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

fn enforce_password_policy(pw: &str) -> AppResult<()> {
    if pw.len() < 8 {
        return Err(AppError::BadRequest("password must be at least 8 characters".into()));
    }
    let has_letter = pw.chars().any(|c| c.is_ascii_alphabetic());
    let has_digit = pw.chars().any(|c| c.is_ascii_digit());
    if !(has_letter && has_digit) {
        return Err(AppError::BadRequest(
            "password must contain at least one letter and one digit".into(),
        ));
    }
    Ok(())
}
