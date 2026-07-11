use anyhow::Result;
use axum::http::{HeaderValue, Method};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

mod api;
mod auth;
mod bootstrap;
mod config;
mod db;
mod error;
mod models;
mod services;
mod state;

use crate::config::AppConfig;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,market_risk_backend=debug,sqlx=warn,tower_http=info")))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = AppConfig::from_env()?;
    tracing::info!(bind_addr = %cfg.bind_addr, db = %cfg.database_url, "starting");

    ensure_sqlite_parent_dir(&cfg.database_url)?;

    let pool = db::connect(&cfg.database_url).await?;
    db::migrate(&pool).await?;
    bootstrap::bootstrap_admin(&pool, &cfg).await?;
    services::view_builder::refresh_all_views(&pool).await?;

    let state = AppState {
        pool,
        config: Arc::new(cfg.clone()),
    };

    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:5173".parse::<HeaderValue>()?,
            "http://127.0.0.1:5173".parse::<HeaderValue>()?,
        ])
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS])
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::AUTHORIZATION,
        ]);

    let app = Router::new()
        .route("/health", get(health))
        .nest("/api/auth", auth::routes())
        .nest("/api", api::routes())
        // Swagger UI (assets embedded — no internet needed). Mounted under /api
        // so the frontend nginx proxy (which only forwards /api/*) can reach it:
        // http://localhost:8081/api/swagger-ui/  (spec at /api/openapi.json)
        .merge(utoipa_swagger_ui::SwaggerUi::new("/api/swagger-ui").url("/api/openapi.json", api::openapi::spec()))
        .with_state(state)
        .layer(cors)
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&cfg.bind_addr).await?;
    tracing::info!("listening on {}", cfg.bind_addr);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

fn ensure_sqlite_parent_dir(url: &str) -> Result<()> {
    let stripped = url.strip_prefix("sqlite://").unwrap_or(url);
    let path = stripped.split('?').next().unwrap_or(stripped);
    if path.is_empty() || path == ":memory:" {
        return Ok(());
    }
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}
