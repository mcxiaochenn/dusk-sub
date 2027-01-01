pub mod auth;
pub mod config;
pub mod db;
pub mod fetcher;
pub mod models;
pub mod parser;
pub mod renderer;
pub mod routes;
pub mod scheduler;

use axum::{
    middleware,
    routing::{get, post, put},
    Router,
};
use reqwest::Client;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio::task::AbortHandle;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub http: Client,
    pub session_token: Option<String>,
    pub active_pulls: Arc<Mutex<HashMap<i64, AbortHandle>>>,
    pub next_tick_at: Arc<RwLock<Option<String>>>,
}

impl AppState {
    pub fn new(pool: SqlitePool, http: Client, session_token: Option<String>) -> Self {
        Self {
            pool,
            http,
            session_token,
            active_pulls: Arc::new(Mutex::new(HashMap::new())),
            next_tick_at: Arc::new(RwLock::new(None)),
        }
    }
}

pub fn build_router(state: AppState) -> Router {
    let protected_api = Router::new()
        .route(
            "/sources",
            get(routes::sources::list_sources).post(routes::sources::create_source),
        )
        .route("/sources/reorder", put(routes::sources::reorder_sources))
        .route(
            "/sources/{id}",
            put(routes::sources::update_source).delete(routes::sources::delete_source),
        )
        .route("/sources/{id}/pull", post(routes::sources::trigger_pull_source))
        .route("/sources/{id}/cancel", post(routes::sources::cancel_pull_source))
        .route("/sources/{id}/nodes", get(routes::sources::preview_source_nodes))
        .route("/templates", get(routes::templates::list_templates))
        .route("/templates/{id}", put(routes::templates::update_template))
        .route("/templates/{id}/pull", post(routes::templates::trigger_pull_template))
        .route(
            "/settings",
            get(routes::settings::get_settings).put(routes::settings::update_settings),
        )
        .route("/settings/rotate-token", post(routes::settings::rotate_token))
        .route("/settings/reset", post(routes::settings::reset_settings))
        .route("/logs", get(routes::settings::list_logs))
        .route("/logs/export", get(routes::settings::export_logs))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::require_auth));

    let public_api = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/version",
            get(|| async {
                axum::Json(serde_json::json!({
                    "version": option_env!("DUSK_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
                    "commit": option_env!("DUSK_COMMIT").unwrap_or("dev"),
                }))
            }),
        )
        .route("/auth/status", get(routes::settings::auth_status))
        .route("/auth/login", post(routes::settings::login));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .nest("/api", public_api.merge(protected_api))
        .route("/sub/{token}", get(routes::subscribe::serve_subscription_auto))
        .route("/sub/{token}/{target}", get(routes::subscribe::serve_subscription))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
