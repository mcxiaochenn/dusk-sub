use chrono::{DateTime, Duration, Utc};
use tracing::info;

use crate::fetcher::{prune_logs, pull_source, pull_template};
use crate::models::{SourceRow, TemplateRow};
use crate::AppState;

pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        let initial_next = (Utc::now() + Duration::seconds(5)).to_rfc3339();
        *state.next_tick_at.write().await = Some(initial_next);
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        loop {
            tick(&state).await;
            let next = (Utc::now() + Duration::seconds(60)).to_rfc3339();
            *state.next_tick_at.write().await = Some(next);
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

async fn tick(state: &AppState) {
    let now = Utc::now();
    prune_logs(&state.pool).await;

    if let Ok(templates) = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates")
        .fetch_all(&state.pool)
        .await
    {
        for tpl in templates {
            if tpl.url.trim().is_empty() {
                continue;
            }
            if is_due(tpl.last_attempt_at.as_deref(), tpl.interval_minutes, now) {
                info!("scheduler: pulling template {}", tpl.name);
                let _ = pull_template(&state.pool, &state.http, &tpl).await;
            }
        }
    }

    if let Ok(sources) = sqlx::query_as::<_, SourceRow>(
        "SELECT * FROM sources WHERE enabled = 1 AND fetch_mode = 'auto' ORDER BY sort_order ASC, id ASC",
    )
    .fetch_all(&state.pool)
    .await
    {
        for src in sources {
            if src.url.trim().is_empty() {
                continue;
            }
            if is_due(src.last_attempt_at.as_deref(), src.interval_minutes, now) {
                info!("scheduler: pulling source {}", src.name);
                let _ = pull_source(&state.pool, &state.http, &src, None, None).await;
            }
        }
    }
}

pub fn compute_next_pull_at(src: &SourceRow) -> Option<String> {
    if src.enabled == 0 || src.fetch_mode != "auto" || src.url.trim().is_empty() {
        return None;
    }
    let mins = src.interval_minutes.max(5);
    match src.last_attempt_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()) {
        Some(parsed) => Some((parsed.with_timezone(&Utc) + Duration::minutes(mins)).to_rfc3339()),
        None => Some(Utc::now().to_rfc3339()),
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
