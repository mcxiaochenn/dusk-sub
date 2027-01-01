use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::db::{generate_token, DEFAULT_EXCLUDE_REGEX};
use crate::fetcher::{insert_log, prune_logs};
use crate::models::{FetchLogRow, SettingsDto, SettingsUpdate};
use crate::AppState;

pub async fn get_settings(
    State(state): State<AppState>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    let map = load_settings_map(&state).await?;
    let next_tick = state.next_tick_at.read().await.clone();
    Ok(Json(SettingsDto {
        sub_token: map.get("sub_token").cloned().unwrap_or_default(),
        profile_name: map
            .get("profile_name")
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "dusk-sub".to_string()),
        global_exclude_regex: map.get("global_exclude_regex").cloned().unwrap_or_default(),
        dedup_enabled: map
            .get("dedup_enabled")
            .map(|v| v == "true")
            .unwrap_or(true),
        filter_invalid_enabled: map
            .get("filter_invalid_enabled")
            .map(|v| v == "true")
            .unwrap_or(true),
        log_retention_days: map
            .get("log_retention_days")
            .and_then(|v| v.parse().ok())
            .unwrap_or(7),
        auth_enabled: state.session_token.is_some(),
        next_scheduler_tick_at: next_tick,
    }))
}

pub async fn update_settings(
    State(state): State<AppState>,
    Json(payload): Json<SettingsUpdate>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    if let Some(name) = payload.profile_name {
        let trimmed = name.trim();
        let val = if trimmed.is_empty() { "dusk-sub" } else { trimmed };
        upsert_setting(&state, "profile_name", val).await?;
    }
    if let Some(regex) = payload.global_exclude_regex {
        upsert_setting(&state, "global_exclude_regex", regex.trim()).await?;
    }
    if let Some(dedup) = payload.dedup_enabled {
        upsert_setting(&state, "dedup_enabled", if dedup { "true" } else { "false" }).await?;
    }
    if let Some(filter_invalid) = payload.filter_invalid_enabled {
        upsert_setting(
            &state,
            "filter_invalid_enabled",
            if filter_invalid { "true" } else { "false" },
        )
        .await?;
    }
    if let Some(days) = payload.log_retention_days {
        let clamped = days.clamp(1, 365);
        upsert_setting(&state, "log_retention_days", &clamped.to_string()).await?;
        prune_logs(&state.pool).await;
    }
    get_settings(State(state)).await
}

pub async fn rotate_token(
    State(state): State<AppState>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    let new_token = generate_token(32);
    upsert_setting(&state, "sub_token", &new_token).await?;
    insert_log(
        &state.pool,
        "system",
        "Token",
        "success",
        "warn",
        0,
        "分发 Token 已重置",
        "",
        0,
    )
    .await;
    get_settings(State(state)).await
}

pub async fn reset_settings(
    State(state): State<AppState>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    upsert_setting(&state, "profile_name", "dusk-sub").await?;
    upsert_setting(&state, "global_exclude_regex", DEFAULT_EXCLUDE_REGEX).await?;
    upsert_setting(&state, "dedup_enabled", "true").await?;
    upsert_setting(&state, "filter_invalid_enabled", "true").await?;
    upsert_setting(&state, "log_retention_days", "7").await?;
    insert_log(
        &state.pool,
        "system",
        "Settings",
        "success",
        "warn",
        0,
        "全局设置已恢复默认",
        "",
        0,
    )
    .await;
    get_settings(State(state)).await
}

#[derive(Deserialize)]
pub struct LogsQuery {
    pub level: Option<String>,
}

pub async fn list_logs(
    State(state): State<AppState>,
    Query(q): Query<LogsQuery>,
) -> Result<Json<Vec<FetchLogRow>>, (StatusCode, String)> {
    let rows = if let Some(lvl) = q.level.filter(|s| !s.is_empty() && s != "all") {
        sqlx::query_as::<_, FetchLogRow>(
            "SELECT * FROM fetch_logs WHERE level = ? ORDER BY id DESC LIMIT 200",
        )
        .bind(lvl)
        .fetch_all(&state.pool)
        .await
    } else {
        sqlx::query_as::<_, FetchLogRow>(
            "SELECT * FROM fetch_logs ORDER BY id DESC LIMIT 200",
        )
        .fetch_all(&state.pool)
        .await
    }
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(rows))
}

pub async fn export_logs(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, FetchLogRow>(
        "SELECT * FROM fetch_logs ORDER BY id DESC LIMIT 1000",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let json = serde_json::to_string_pretty(&rows)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"dusk-sub-logs.json\"",
            ),
        ],
        json,
    ))
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub token: Option<String>,
    pub auth_enabled: bool,
}

pub async fn auth_status(State(state): State<AppState>) -> Json<LoginResponse> {
    Json(LoginResponse {
        token: None,
        auth_enabled: state.session_token.is_some(),
    })
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, StatusCode> {
    let Some(expected) = &state.session_token else {
        return Ok(Json(LoginResponse {
            token: None,
            auth_enabled: false,
        }));
    };
    let derived = crate::auth::derive_session_token(&payload.password);
    if &derived == expected {
        Ok(Json(LoginResponse {
            token: Some(derived),
            auth_enabled: true,
        }))
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

pub async fn load_settings_map(
    state: &AppState,
) -> Result<HashMap<String, String>, (StatusCode, String)> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(rows.into_iter().collect())
}

async fn upsert_setting(
    state: &AppState,
    key: &str,
    value: &str,
) -> Result<(), (StatusCode, String)> {
    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(value)
        .execute(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(())
}
