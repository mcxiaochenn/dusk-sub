use anyhow::Result;
use chrono::Utc;
use rand::Rng;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};
use std::path::Path;
use std::str::FromStr;

pub const DEFAULT_EXCLUDE_REGEX: &str =
    r"(?i)(?:导航页|官网|流量|到期|剩余|订阅|网址|重置|公告|失联)";
pub const DEFAULT_MIHOMO_TEMPLATE_URL: &str =
    "https://fastly.jsdelivr.net/gh/mcxiaochenn/net-rules-cn@main/configs/mihomo/Mihomo_SubStore_Template.yaml";
pub const DEFAULT_LOON_TEMPLATE_URL: &str =
    "https://fastly.jsdelivr.net/gh/mcxiaochenn/net-rules-cn@main/configs/loon/Loon_Sample_Config.lcf";

pub async fn init_pool(database_url: &str) -> Result<SqlitePool> {
    if let Some(path_str) = database_url.strip_prefix("sqlite://") {
        if path_str != ":memory:" {
            if let Some(parent) = Path::new(path_str).parent() {
                if !parent.as_os_str().is_empty() {
                    tokio::fs::create_dir_all(parent).await?;
                }
            }
        }
    }

    let opts = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    seed_defaults(&pool).await?;

    Ok(pool)
}

pub fn generate_token(len: usize) -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::rng();
    (0..len)
        .map(|_| {
            let idx = rng.random_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect()
}

async fn seed_defaults(pool: &SqlitePool) -> Result<()> {
    let token = generate_token(32);
    let defaults = [
        ("sub_token", token.as_str()),
        ("profile_name", "dusk-sub"),
        ("global_exclude_regex", DEFAULT_EXCLUDE_REGEX),
        ("dedup_enabled", "true"),
        ("filter_invalid_enabled", "true"),
        ("log_retention_days", "7"),
    ];

    for (k, v) in defaults {
        sqlx::query("INSERT OR IGNORE INTO settings (key, value) VALUES (?, ?)")
            .bind(k)
            .bind(v)
            .execute(pool)
            .await?;
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT OR IGNORE INTO templates (name, kind, url, interval_minutes, cached_content, created_at, updated_at)
         VALUES (?, ?, ?, ?, '', ?, ?)",
    )
    .bind("mihomo-cn")
    .bind("mihomo")
    .bind(DEFAULT_MIHOMO_TEMPLATE_URL)
    .bind(1440_i64)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT OR IGNORE INTO templates (name, kind, url, interval_minutes, cached_content, created_at, updated_at)
         VALUES (?, ?, ?, ?, '', ?, ?)",
    )
    .bind("loon-cn")
    .bind("loon")
    .bind(DEFAULT_LOON_TEMPLATE_URL)
    .bind(1440_i64)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok(())
}
