use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde_json::{json, Value};

use crate::fetcher::{insert_log, pull_source};
use crate::models::{
    PullRequest, PullResult, ReorderRequest, SourceCreate, SourceDto, SourceRow, SourceUpdate,
};
use crate::scheduler::compute_next_pull_at;
use crate::AppState;

pub async fn list_sources(
    State(state): State<AppState>,
) -> Result<Json<Vec<SourceDto>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, SourceRow>(
        "SELECT * FROM sources ORDER BY sort_order ASC, id ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(internal_err)?;

    let active = state.active_pulls.lock().await;
    let dtos = rows
        .into_iter()
        .map(|row| {
            let pulling = active.contains_key(&row.id);
            let next_pull_at = compute_next_pull_at(&row);
            SourceDto {
                row,
                pulling,
                next_pull_at,
            }
        })
        .collect();

    Ok(Json(dtos))
}

pub async fn create_source(
    State(state): State<AppState>,
    Json(payload): Json<SourceCreate>,
) -> Result<(StatusCode, Json<SourceDto>), (StatusCode, String)> {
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
    let max_order: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(sort_order), 0) FROM sources")
            .fetch_one(&state.pool)
            .await
            .unwrap_or(0);

    let res = sqlx::query(
        "INSERT INTO sources (name, prefix, url, fetch_mode, interval_minutes, enabled, user_agent, exclude_regex, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(&payload.prefix)
    .bind(payload.url.trim())
    .bind(mode)
    .bind(interval)
    .bind(if payload.enabled { 1_i64 } else { 0_i64 })
    .bind(payload.user_agent.trim())
    .bind(payload.exclude_regex.trim())
    .bind(max_order + 1)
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

    // 首次添加且填有链接时，自动在后台异步拉取一次
    let mut pulling = false;
    if row.enabled != 0 && !row.url.trim().is_empty() {
        spawn_pull_task(state.clone(), row.clone(), None, None).await;
        pulling = true;
    }

    let next_pull_at = compute_next_pull_at(&row);
    Ok((
        StatusCode::CREATED,
        Json(SourceDto {
            row,
            pulling,
            next_pull_at,
        }),
    ))
}

pub async fn update_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<SourceUpdate>,
) -> Result<Json<SourceDto>, (StatusCode, String)> {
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

    let pulling = state.active_pulls.lock().await.contains_key(&id);
    let next_pull_at = compute_next_pull_at(&row);
    Ok(Json(SourceDto {
        row,
        pulling,
        next_pull_at,
    }))
}

pub async fn reorder_sources(
    State(state): State<AppState>,
    Json(payload): Json<ReorderRequest>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut tx = state.pool.begin().await.map_err(internal_err)?;
    for (idx, id) in payload.ids.iter().enumerate() {
        sqlx::query("UPDATE sources SET sort_order = ? WHERE id = ?")
            .bind((idx + 1) as i64)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(internal_err)?;
    }
    tx.commit().await.map_err(internal_err)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    if let Some(handle) = state.active_pulls.lock().await.remove(&id) {
        handle.abort();
    }
    sqlx::query("DELETE FROM sources WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(internal_err)?;
    Ok(StatusCode::NO_CONTENT)
}

/// 异步触发拉取（支持随时通过 /cancel 取消）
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
        .and_then(|p| p.override_url.clone())
        .filter(|s| !s.trim().is_empty());
    let raw_content = payload
        .as_ref()
        .and_then(|p| p.raw_content.clone())
        .filter(|s| !s.trim().is_empty());

    spawn_pull_task(state, src.clone(), override_url, raw_content).await;

    Ok(Json(PullResult {
        ok: true,
        node_count: src.node_count as usize,
        message: "已开始异步拉取".to_string(),
    }))
}

pub async fn cancel_pull_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<PullResult>, (StatusCode, String)> {
    let name: String = sqlx::query_scalar("SELECT name FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .unwrap_or_else(|| format!("#{id}"));

    let removed = state.active_pulls.lock().await.remove(&id);
    if let Some(handle) = removed {
        handle.abort();
        insert_log(
            &state.pool,
            "source",
            &name,
            "error",
            "warn",
            0,
            "已手动取消拉取",
            "",
            0,
        )
        .await;
        Ok(Json(PullResult {
            ok: true,
            node_count: 0,
            message: "已取消拉取".to_string(),
        }))
    } else {
        Ok(Json(PullResult {
            ok: false,
            node_count: 0,
            message: "当前无进行中的任务".to_string(),
        }))
    }
}

async fn spawn_pull_task(
    state: AppState,
    src: SourceRow,
    override_url: Option<String>,
    raw_content: Option<String>,
) {
    let id = src.id;
    let state_clone = state.clone();
    let handle = tokio::spawn(async move {
        let _ = pull_source(
            &state_clone.pool,
            &state_clone.http,
            &src,
            override_url.as_deref(),
            raw_content.as_deref(),
        )
        .await;
        state_clone.active_pulls.lock().await.remove(&id);
    });

    let abort_handle = handle.abort_handle();
    let mut map = state.active_pulls.lock().await;
    if let Some(prev) = map.insert(id, abort_handle) {
        prev.abort();
    }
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
