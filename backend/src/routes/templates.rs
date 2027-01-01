use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;

use crate::fetcher::pull_template;
use crate::models::{PullResult, TemplateRow, TemplateUpdate};
use crate::AppState;

pub async fn list_templates(
    State(state): State<AppState>,
) -> Result<Json<Vec<TemplateRow>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates ORDER BY id ASC")
        .fetch_all(&state.pool)
        .await
        .map_err(internal_err)?;
    Ok(Json(rows))
}

pub async fn update_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<TemplateUpdate>,
) -> Result<Json<TemplateRow>, (StatusCode, String)> {
    let existing = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .ok_or((StatusCode::NOT_FOUND, "模板不存在".into()))?;

    let url = payload
        .url
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.url);
    let interval_minutes = payload
        .interval_minutes
        .map(|v| v.max(10))
        .unwrap_or(existing.interval_minutes);
    let cached_content = payload.cached_content.unwrap_or(existing.cached_content);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "UPDATE templates SET url = ?, interval_minutes = ?, cached_content = ?, updated_at = ? WHERE id = ?",
    )
    .bind(&url)
    .bind(interval_minutes)
    .bind(&cached_content)
    .bind(&now)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(internal_err)?;

    let row = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(internal_err)?;

    Ok(Json(row))
}

pub async fn trigger_pull_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<PullResult>, (StatusCode, String)> {
    let tpl = sqlx::query_as::<_, TemplateRow>("SELECT * FROM templates WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal_err)?
        .ok_or((StatusCode::NOT_FOUND, "模板不存在".into()))?;

    let res = pull_template(&state.pool, &state.http, &tpl).await;
    Ok(Json(res))
}

fn internal_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}
