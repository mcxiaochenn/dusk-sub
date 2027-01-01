use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
};

use crate::models::{SourceRow, TemplateRow};
use crate::renderer::{build_merged_nodes, loon::render_loon_list, mihomo};
use crate::routes::settings::load_settings_map;
use crate::AppState;

/// 零回源分发端点：始终读取本地 SQLite 快照，绝不向上游机场发请求
pub async fn serve_subscription(
    State(state): State<AppState>,
    Path((token, target)): Path<(String, String)>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let settings = load_settings_map(&state).await?;
    let expected = settings.get("sub_token").map(String::as_str).unwrap_or("");
    if expected.is_empty() || token != expected {
        return Err((StatusCode::NOT_FOUND, "Not Found".into()));
    }

    let sources = sqlx::query_as::<_, SourceRow>("SELECT * FROM sources ORDER BY id ASC")
        .fetch_all(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let global_exclude = settings
        .get("global_exclude_regex")
        .map(String::as_str)
        .unwrap_or("");
    let dedup = settings
        .get("dedup_enabled")
        .map(|v| v == "true")
        .unwrap_or(true);

    let merged = build_merged_nodes(&sources, global_exclude, dedup);

    match target.as_str() {
        "mihomo.yaml" | "clash.yaml" => {
            let tpl = sqlx::query_as::<_, TemplateRow>(
                "SELECT * FROM templates WHERE kind = 'mihomo' ORDER BY id ASC LIMIT 1",
            )
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            let tpl_str = tpl.map(|t| t.cached_content).unwrap_or_default();
            let yaml = mihomo::render_mihomo_config(&tpl_str, &merged)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

            Ok((
                [
                    (header::CONTENT_TYPE, "text/yaml; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                yaml,
            ))
        }
        "proxies.yaml" => {
            let yaml = mihomo::render_proxies_only(&merged)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            Ok((
                [
                    (header::CONTENT_TYPE, "text/yaml; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                yaml,
            ))
        }
        "loon.list" => {
            let text = render_loon_list(&merged);
            Ok((
                [
                    (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                text,
            ))
        }
        _ => Err((StatusCode::NOT_FOUND, "Unsupported target".into())),
    }
}
