use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde_json::{json, Value};

use crate::fetcher::pull_source;
use crate::models::{PullRequest, PullResult, SourceCreate, SourceRow, SourceUpdate};
use crate::AppState;

pub async fn list_sources(
    State(state): State<AppState>,
) -> Result<Json<Vec<SourceRow>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources ORDER BY id ASC")
        .fetch_all(&state.pool)
        .await
        .map_err(internal_err)?;
    Ok(Json(rows))
}

pub async fn create_source(
    State(state): State<AppState>,
    Json(payload): Json<SourceCreate>,
) -> Result<(StatusCode, Json<SourceRow>), (StatusCode, String)> {
    let name = payload.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "名称不能为空".into()));
    }
    let mode = if payload.fetch_mode == "manual" {
        "manual"
    } else {
        "auto"
    };
    let now = Utc::now().to_rfc3339();
    let interval = payload.interval_minutes.max(5);

    let res = sqlx::query(
        "INSERT INTO sources (name, prefix, url, fetch_mode, interval_minutes, enabled, user_agent, exclude_regex, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(&payload.prefix)
    .bind(payload.url.trim())
    .bind(mode)
    .bind(interval)
    .bind(if payload.enabled { 1_i64 } else { 0_i64 })
    .bind(payload.user_agent.trim())
    .bind(payload.exclude_regex.trim())
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("创建失败: {e}")))?;

    let row = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources WHERE id = ?")
        .bind(res.last_insert_rowid())
        .fetch_one(&state.pool)
        .await
        .map_err(internal_err)?;

    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn update_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<SourceUpdate>,
) -> Result<Json<SourceRow>, (StatusCode, String)> {
    let existing = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .ok_or((StatusCode::NOT_FOUND, "订阅源不存在".into()))?;

    let name = payload
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let prefix = payload.prefix.unwrap_or(existing.prefix);
    let url = payload
        .url
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.url);
    let fetch_mode = payload
        .fetch_mode
        .map(|m| if m == "manual" { "manual" } else { "auto" }.to_string())
        .unwrap_or(existing.fetch_mode);
    let interval_minutes = payload
        .interval_minutes
        .map(|v| v.max(5))
        .unwrap_or(existing.interval_minutes);
    let enabled = payload
        .enabled
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or(existing.enabled);
    let user_agent = payload
        .user_agent
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.user_agent);
    let exclude_regex = payload
        .exclude_regex
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.exclude_regex);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE sources
         SET name = ?, prefix = ?, url = ?, fetch_mode = ?, interval_minutes = ?,
             enabled = ?, user_agent = ?, exclude_regex = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(&name)
    .bind(&prefix)
    .bind(&url)
    .bind(&fetch_mode)
    .bind(interval_minutes)
    .bind(enabled)
    .bind(&user_agent)
    .bind(&exclude_regex)
    .bind(&now)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::BAD_REQUEST, format!("更新失败: {e}")))?;

    let row = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(internal_err)?;

    Ok(Json(row))
}

pub async fn delete_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    sqlx::query("DELETE FROM sources WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(internal_err)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn trigger_pull_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<PullRequest>>,
) -> Result<Json<PullResult>, (StatusCode, String)> {
    let src = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .ok_or((StatusCode::NOT_FOUND, "订阅源不存在".into()))?;

    let override_url = payload
        .as_ref()
        .and_then(|p| p.override_url.as_deref());
    let raw_content = payload
        .as_ref()
        .and_then(|p| p.raw_content.as_deref());

    let res = pull_source(&state.pool, &state.http, &src, override_url, raw_content).await;
    Ok(Json(res))
}

pub async fn preview_source_nodes(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let src = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .ok_or((StatusCode::NOT_FOUND, "订阅源不存在".into()))?;

    let nodes: Vec<Value> = serde_json::from_str(&src.cached_nodes_json).unwrap_or_default();
    let summary: Vec<Value> = nodes
        .iter()
        .map(|n| {
            json!({
                "name": n.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                "type": n.get("type").and_then(|v| v.as_str()).unwrap_or(""),
                "server": n.get("server").and_then(|v| v.as_str()).unwrap_or(""),
                "port": n.get("port").and_then(|v| v.as_u64()).unwrap_or(0),
            })
        })
        .collect();

    Ok(Json(json!({ "nodes": summary, "total": summary.len() })))
}

fn internal_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}
