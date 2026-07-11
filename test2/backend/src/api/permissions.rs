use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/permissions/tables", get(list_table).post(upsert_table))
        .route("/permissions/tables/{id}", axum::routing::delete(delete_table))
        .route("/permissions/roles", get(list_roles))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TablePermissionRow {
    pub permission_id: i64,
    pub role_id: i64,
    pub role_name: String,
    pub target_schema: String,
    pub target_table: String,
    pub can_read: i64,
    pub can_write: i64,
    pub row_filter: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RoleRow {
    pub role_id: i64,
    pub role_name: String,
    pub description: Option<String>,
}

async fn list_table(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<TablePermissionRow>>> {
    let rows: Vec<TablePermissionRow> = sqlx::query_as::<_, TablePermissionRow>(
        r#"
        SELECT tp.permission_id, tp.role_id, rm.role_name,
               tp.target_schema, tp.target_table, tp.can_read, tp.can_write, tp.row_filter
        FROM TABLE_PERMISSION tp
        JOIN ROLE_MASTER rm ON rm.role_id = tp.role_id
        ORDER BY rm.role_name, tp.target_schema, tp.target_table
        "#,
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn list_roles(
    State(state): State<AppState>,
    _user: AuthenticatedUser,
) -> AppResult<Json<Vec<RoleRow>>> {
    let rows: Vec<RoleRow> = sqlx::query_as::<_, RoleRow>(
        "SELECT role_id, role_name, description FROM ROLE_MASTER ORDER BY role_name",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct UpsertBody {
    pub role_id: i64,
    pub target_schema: String,
    pub target_table: String,
    #[serde(default = "one")]
    pub can_read: i64,
    #[serde(default = "zero")]
    pub can_write: i64,
    pub row_filter: Option<String>,
}
fn one() -> i64 { 1 }
fn zero() -> i64 { 0 }

async fn upsert_table(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(body): Json<UpsertBody>,
) -> AppResult<Json<TablePermissionRow>> {
    user.require_role("ADMINISTRATOR")?;
    // Postgres UPSERT via ON CONFLICT
    sqlx::query(
        r#"
        INSERT INTO TABLE_PERMISSION (role_id, target_schema, target_table, can_read, can_write, row_filter)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (role_id, target_schema, target_table)
        DO UPDATE SET can_read = EXCLUDED.can_read, can_write = EXCLUDED.can_write, row_filter = EXCLUDED.row_filter
        "#,
    )
    .bind(body.role_id)
    .bind(&body.target_schema)
    .bind(&body.target_table)
    .bind(body.can_read)
    .bind(body.can_write)
    .bind(&body.row_filter)
    .execute(&state.pool)
    .await?;

    let row: TablePermissionRow = sqlx::query_as::<_, TablePermissionRow>(
        r#"
        SELECT tp.permission_id, tp.role_id, rm.role_name,
               tp.target_schema, tp.target_table, tp.can_read, tp.can_write, tp.row_filter
        FROM TABLE_PERMISSION tp
        JOIN ROLE_MASTER rm ON rm.role_id = tp.role_id
        WHERE tp.role_id = $1 AND tp.target_schema = $2 AND tp.target_table = $3
        "#,
    )
    .bind(body.role_id)
    .bind(&body.target_schema)
    .bind(&body.target_table)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

async fn delete_table(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthenticatedUser,
) -> AppResult<axum::http::StatusCode> {
    user.require_role("ADMINISTRATOR")?;
    let r = sqlx::query("DELETE FROM TABLE_PERMISSION WHERE permission_id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

