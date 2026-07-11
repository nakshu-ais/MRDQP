use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::services::query_engine::{self, QueryRequest, QueryResponse};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/data/query", post(run_adhoc))
        .route("/queries", get(list_saved).post(save_query))
        .route("/queries/{id}", get(get_saved).delete(delete_saved))
        .route("/queries/{id}/run", post(run_saved))
}

async fn run_adhoc(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(req): Json<QueryRequest>,
) -> AppResult<Json<QueryResponse>> {
    let resp = query_engine::execute(&state.pool, &user.0.roles, &user.0.username, &req)
        .await
        .map_err(map_query_error)?;
    Ok(Json(resp))
}

fn map_query_error(e: anyhow::Error) -> AppError {
    let msg = e.to_string();
    if msg.contains("not in allow-list")
        || msg.contains("not allowed")
        || msg.contains("forbidden")
        || msg.contains("expects")
    {
        if msg.contains("forbidden") {
            AppError::Forbidden
        } else {
            AppError::BadRequest(msg)
        }
    } else {
        AppError::Internal(e)
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SavedQuery {
    pub query_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub query_payload: String,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: Option<String>,
}

async fn list_saved(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<SavedQuery>>> {
    let rows: Vec<SavedQuery> = sqlx::query_as::<_, SavedQuery>(
        "SELECT * FROM QUERY_DEFINITION ORDER BY name",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn get_saved(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthenticatedUser,
) -> AppResult<Json<SavedQuery>> {
    let row: Option<SavedQuery> = sqlx::query_as::<_, SavedQuery>(
        "SELECT * FROM QUERY_DEFINITION WHERE query_id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    row.map(Json).ok_or(AppError::NotFound)
}

#[derive(Debug, Deserialize)]
pub struct SavePayload {
    pub name: String,
    pub description: Option<String>,
    pub query_payload: serde_json::Value,
}

async fn save_query(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<SavePayload>,
) -> AppResult<Json<SavedQuery>> {
    let payload_str = body.query_payload.to_string();
    let (id,): (i64,) = sqlx::query_as::<_, (i64,)>(
        r#"
        INSERT INTO QUERY_DEFINITION (name, description, query_payload, created_by)
        VALUES ($1, $2, $3, $4)
        RETURNING query_id
        "#,
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&payload_str)
    .bind(&user.0.username)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            AppError::Conflict(format!("query named {:?} already exists", body.name))
        }
        _ => AppError::Sqlx(e),
    })?;
    let row: SavedQuery = sqlx::query_as::<_, SavedQuery>(
        "SELECT * FROM QUERY_DEFINITION WHERE query_id = $1",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

async fn delete_saved(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("ADMINISTRATOR")?;
    let r = sqlx::query("DELETE FROM QUERY_DEFINITION WHERE query_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn run_saved(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<Json<QueryResponse>> {
    let saved: SavedQuery = sqlx::query_as::<_, SavedQuery>(
        "SELECT * FROM QUERY_DEFINITION WHERE query_id = $1",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::RowNotFound => AppError::NotFound,
        e => AppError::Sqlx(e),
    })?;
    let req: QueryRequest = serde_json::from_str(&saved.query_payload)
        .map_err(|e| AppError::BadRequest(format!("saved payload invalid: {e}")))?;
    let resp = query_engine::execute(&state.pool, &user.0.roles, &user.0.username, &req)
        .await
        .map_err(map_query_error)?;
    Ok(Json(resp))
}
