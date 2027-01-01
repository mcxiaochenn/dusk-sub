use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::db::generate_token;
use crate::models::{FetchLogRow, SettingsDto, SettingsUpdate};
use crate::AppState;

pub async fn get_settings(
    State(state): State<AppState>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    let map = load_settings_map(&state).await?;
    Ok(Json(SettingsDto {
        sub_token: map.get("sub_token").cloned().unwrap_or_default(),
        global_exclude_regex: map.get("global_exclude_regex").cloned().unwrap_or_default(),
        dedup_enabled: map
            .get("dedup_enabled")
            .map(|v| v == "true")
            .unwrap_or(true),
        auth_enabled: state.session_token.is_some(),
    }))
}

pub async fn update_settings(
    State(state): State<AppState>,
    Json(payload): Json<SettingsUpdate>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    if let Some(regex) = payload.global_exclude_regex {
        upsert_setting(&state, "global_exclude_regex", regex.trim()).await?;
    }
    if let Some(dedup) = payload.dedup_enabled {
        upsert_setting(&state, "dedup_enabled", if dedup { "true" } else { "false" }).await?;
    }
    get_settings(State(state)).await
}

pub async fn rotate_token(
    State(state): State<AppState>,
) -> Result<Json<SettingsDto>, (StatusCode, String)> {
    let new_token = generate_token(32);
    upsert_setting(&state, "sub_token", &new_token).await?;
    get_settings(State(state)).await
}

pub async fn list_logs(
    State(state): State<AppState>,
) -> Result<Json<Vec<FetchLogRow>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, FetchLogRow>(
        "SELECT * FROM fetch_logs ORDER BY id DESC LIMIT 100",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(rows))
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
