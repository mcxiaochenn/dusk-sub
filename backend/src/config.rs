use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub listen_addr: String,
    pub database_url: String,
    pub admin_password: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let listen_addr =
            env::var("DUSK_LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
        let database_url =
            env::var("DUSK_DATABASE_URL").unwrap_or_else(|_| "sqlite://data/dusk-sub.db".to_string());
        let admin_password = env::var("DUSK_ADMIN_PASSWORD")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Self {
            listen_addr,
            database_url,
            admin_password,
        }
    }
}
