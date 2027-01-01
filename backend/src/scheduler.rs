use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use sqlx::SqlitePool;
use tracing::info;

use crate::fetcher::{pull_source, pull_template};
use crate::models::{SourceRow, TemplateRow};

pub fn spawn_scheduler(pool: SqlitePool, client: Client) {
    tokio::spawn(async move {
        // 启动 5 秒后首轮巡检（自动拉取尚未缓存的模板与到期 auto 机场）
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        loop {
            tick(&pool, &client).await;
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

async fn tick(pool: &SqlitePool, client: &Client) {
    let now = Utc::now();

    if let Ok(templates) = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates")
        .fetch_all(pool)
        .await
    {
        for tpl in templates {
            if tpl.url.trim().is_empty() {
                continue;
            }
            if is_due(tpl.last_attempt_at.as_deref(), tpl.interval_minutes, now) {
                info!("scheduler: pulling template {}", tpl.name);
                let _ = pull_template(pool, client, &tpl).await;
            }
        }
    }

    if let Ok(sources) = sqlx::query_as::<_, SourceRow>(
        "SELECT * FROM sources WHERE enabled = 1 AND fetch_mode = 'auto'",
    )
    .fetch_all(pool)
    .await
    {
        for src in sources {
            if src.url.trim().is_empty() {
                continue;
            }
            if is_due(src.last_attempt_at.as_deref(), src.interval_minutes, now) {
                info!("scheduler: pulling source {}", src.name);
                let _ = pull_source(pool, client, &src, None, None).await;
            }
        }
    }
}

fn is_due(last_attempt: Option<&str>, interval_minutes: i64, now: DateTime<Utc>) -> bool {
    let Some(ts) = last_attempt else {
        return true;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(ts) else {
        return true;
    };
    let mins = interval_minutes.max(5);
    now.signed_duration_since(parsed.with_timezone(&Utc)) >= Duration::minutes(mins)
}
