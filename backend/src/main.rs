use anyhow::Result;
use dusk_sub_backend::{
    auth::derive_session_token,
    build_router,
    config::AppConfig,
    db::init_pool,
    fetcher::build_http_client,
    scheduler::spawn_scheduler,
    AppState,
};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dusk_sub_backend=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = AppConfig::from_env();
    let pool = init_pool(&cfg.database_url).await?;
    let http = build_http_client();
    let session_token = cfg.admin_password.as_deref().map(derive_session_token);

    spawn_scheduler(pool.clone(), http.clone());

    let state = AppState {
        pool,
        http,
        session_token,
    };

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    info!("dusk-sub backend listening on {}", cfg.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
