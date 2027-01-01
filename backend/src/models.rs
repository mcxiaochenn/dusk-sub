use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SourceRow {
    pub id: i64,
    pub name: String,
    pub prefix: String,
    pub url: String,
    pub fetch_mode: String,
    pub interval_minutes: i64,
    pub enabled: i64,
    pub user_agent: String,
    pub exclude_regex: String,
    #[serde(skip_serializing, default)]
    pub cached_nodes_json: String,
    pub node_count: i64,
    pub sub_userinfo: String,
    pub last_success_at: Option<String>,
    pub last_attempt_at: Option<String>,
    pub last_error: String,
    #[serde(default)]
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceDto {
    #[serde(flatten)]
    pub row: SourceRow,
    pub pulling: bool,
    pub next_pull_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceCreate {
    pub name: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub url: String,
    #[serde(default = "default_fetch_mode")]
    pub fetch_mode: String,
    #[serde(default = "default_interval")]
    pub interval_minutes: i64,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default = "default_ua")]
    pub user_agent: String,
    #[serde(default)]
    pub exclude_regex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceUpdate {
    pub name: Option<String>,
    pub prefix: Option<String>,
    pub url: Option<String>,
    pub fetch_mode: Option<String>,
    pub interval_minutes: Option<i64>,
    pub enabled: Option<bool>,
    pub user_agent: Option<String>,
    pub exclude_regex: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReorderRequest {
    pub ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullRequest {
    pub override_url: Option<String>,
    pub raw_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TemplateRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub url: String,
    pub interval_minutes: i64,
    pub cached_content: String,
    pub last_success_at: Option<String>,
    pub last_attempt_at: Option<String>,
    pub last_error: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateUpdate {
    pub url: Option<String>,
    pub interval_minutes: Option<i64>,
    pub cached_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct FetchLogRow {
    pub id: i64,
    pub target_type: String,
    pub target_name: String,
    pub status: String,
    #[serde(default = "default_level")]
    pub level: String,
    pub node_count: i64,
    pub message: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub duration_ms: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsDto {
    pub sub_token: String,
    pub profile_name: String,
    pub global_exclude_regex: String,
    pub dedup_enabled: bool,
    pub filter_invalid_enabled: bool,
    pub log_retention_days: i64,
    pub auth_enabled: bool,
    pub next_scheduler_tick_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsUpdate {
    pub profile_name: Option<String>,
    pub global_exclude_regex: Option<String>,
    pub dedup_enabled: Option<bool>,
    pub filter_invalid_enabled: Option<bool>,
    pub log_retention_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResult {
    pub ok: bool,
    pub node_count: usize,
    pub message: String,
}

fn default_fetch_mode() -> String {
    "auto".to_string()
}
fn default_interval() -> i64 {
    720
}
fn default_enabled() -> bool {
    true
}
fn default_ua() -> String {
    "FlClash/v0.8.91 clash-verge Platform/windows".to_string()
}
fn default_level() -> String {
    "info".to_string()
}
