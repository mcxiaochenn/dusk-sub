use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::time::Instant;

use crate::fetcher::insert_log;
use crate::models::{SourceRow, TemplateRow};
use crate::renderer::{build_merged_nodes, loon::render_loon_list, mihomo};
use crate::routes::settings::load_settings_map;
use crate::AppState;

const BROWSER_BLOCK_HTML: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>403 · dusk-sub</title>
  <style>
    :root { color-scheme: dark; }
    body {
      margin: 0; min-height: 100vh; display: grid; place-items: center;
      background: #09090b; color: #fafafa;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    }
    .box {
      max-width: 380px; width: calc(100% - 2rem); padding: 28px 24px;
      border: 1px solid #27272a; border-radius: 12px; background: #111113;
      text-align: center;
    }
    .code { font-size: 12px; letter-spacing: .12em; color: #a1a1aa; margin-bottom: 10px; }
    h1 { margin: 0 0 8px; font-size: 17px; font-weight: 600; }
    p { margin: 0; font-size: 13px; color: #a1a1aa; line-height: 1.6; }
  </style>
</head>
<body>
  <div class="box">
    <div class="code">403 FORBIDDEN</div>
    <h1>仅限代理客户端拉取</h1>
    <p>此链接为订阅分发接口，已拒绝浏览器直接访问。请在 FlClash、Mihomo 或 Loon 中导入使用。</p>
  </div>
</body>
</html>"#;

/// 自适应入口：GET /sub/:token -> 按客户端 User-Agent 智能返回 mihomo.yaml 或 loon.list
pub async fn serve_subscription_auto(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    serve_inner(state, headers, token, "auto".to_string()).await
}

/// 显式格式入口：GET /sub/:token/:target
pub async fn serve_subscription(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((token, target)): Path<(String, String)>,
) -> Response {
    serve_inner(state, headers, token, target).await
}

async fn serve_inner(state: AppState, headers: HeaderMap, token: String, target: String) -> Response {
    let started = Instant::now();
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let client_ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-")
        .to_string();

    let detail = format!("GET /sub/***/{target}\nIP: {client_ip}\nUser-Agent: {ua}\nAccept: {accept}");

    // 安全回退：拦截浏览器直接打开订阅链接
    if is_browser_request(&ua, &accept) {
        let ms = started.elapsed().as_millis() as i64;
        insert_log(
            &state.pool,
            "request",
            &target,
            "error",
            "warn",
            0,
            &format!("已拦截浏览器直接访问 ({client_ip})"),
            &detail,
            ms,
        )
        .await;
        return (StatusCode::FORBIDDEN, Html(BROWSER_BLOCK_HTML)).into_response();
    }

    let settings = match load_settings_map(&state).await {
        Ok(s) => s,
        Err((code, msg)) => return (code, msg).into_response(),
    };
    let expected = settings.get("sub_token").map(String::as_str).unwrap_or("");
    if expected.is_empty() || token != expected {
        let ms = started.elapsed().as_millis() as i64;
        insert_log(
            &state.pool,
            "request",
            &target,
            "error",
            "warn",
            0,
            &format!("无效 Token ({client_ip})"),
            &detail,
            ms,
        )
        .await;
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    }

    let resolved_target = if target == "auto" {
        detect_target_from_ua(&ua)
    } else {
        target.as_str()
    };

    let sources = match sqlx::query_as::<_, SourceRow>(
        "SELECT * FROM sources ORDER BY sort_order ASC, id ASC",
    )
    .fetch_all(&state.pool)
    .await
    {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };

    let global_exclude = settings
        .get("global_exclude_regex")
        .map(String::as_str)
        .unwrap_or("");
    let dedup = settings
        .get("dedup_enabled")
        .map(|v| v == "true")
        .unwrap_or(true);
    let filter_invalid = settings
        .get("filter_invalid_enabled")
        .map(|v| v == "true")
        .unwrap_or(true);

    let merged = build_merged_nodes(&sources, global_exclude, dedup, filter_invalid);
    let count = merged.len() as i64;
    let profile_name = settings
        .get("profile_name")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("dusk-sub");

    let build_disposition = |ext: &str| -> HeaderValue {
        let safe_ascii: String = profile_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect();
        let fallback_name = if safe_ascii.is_empty() {
            "dusk-sub"
        } else {
            safe_ascii.as_str()
        };
        let encoded = utf8_percent_encode(profile_name, NON_ALPHANUMERIC).to_string();
        let val = format!(
            "attachment; filename=\"{fallback_name}{ext}\"; filename*=UTF-8''{encoded}{ext}"
        );
        HeaderValue::from_str(&val)
            .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"dusk-sub.yaml\""))
    };

    let response = match resolved_target {
        "mihomo.yaml" | "clash.yaml" => {
            let tpl = sqlx::query_as::<_, TemplateRow>(
                "SELECT * FROM templates WHERE kind = 'mihomo' ORDER BY id ASC LIMIT 1",
            )
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten();

            let tpl_str = tpl.map(|t| t.cached_content).unwrap_or_default();
            match mihomo::render_mihomo_config(&tpl_str, &merged) {
                Ok(yaml) => (
                    [
                        (
                            header::CONTENT_TYPE,
                            HeaderValue::from_static("text/yaml; charset=utf-8"),
                        ),
                        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                        (header::CONTENT_DISPOSITION, build_disposition(".yaml")),
                    ],
                    yaml,
                )
                    .into_response(),
                Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            }
        }
        "proxies.yaml" => match mihomo::render_proxies_only(&merged) {
            Ok(yaml) => (
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/yaml; charset=utf-8"),
                    ),
                    (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                    (header::CONTENT_DISPOSITION, build_disposition(".yaml")),
                ],
                yaml,
            )
                .into_response(),
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        "loon.list" => {
            let text = render_loon_list(&merged);
            (
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/plain; charset=utf-8"),
                    ),
                    (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                    (header::CONTENT_DISPOSITION, build_disposition(".list")),
                ],
                text,
            )
                .into_response()
        }
        _ => return (StatusCode::NOT_FOUND, "Unsupported target").into_response(),
    };

    let ms = started.elapsed().as_millis() as i64;
    let short_ua = if ua.is_empty() { "-" } else { ua.split_whitespace().next().unwrap_or(&ua) };
    insert_log(
        &state.pool,
        "request",
        resolved_target,
        "success",
        "info",
        count,
        &format!("GET {resolved_target} · {short_ua} · {client_ip} ({ms}ms)"),
        &detail,
        ms,
    )
    .await;

    response
}

fn detect_target_from_ua(ua: &str) -> &'static str {
    let lower = ua.to_ascii_lowercase();
    if lower.contains("loon") {
        "loon.list"
    } else {
        "mihomo.yaml"
    }
}

fn is_browser_request(ua: &str, accept: &str) -> bool {
    let ua_l = ua.to_ascii_lowercase();
    let acc_l = accept.to_ascii_lowercase();
    let is_proxy_client = [
        "clash",
        "mihomo",
        "flclash",
        "loon",
        "shadowrocket",
        "surge",
        "stash",
        "v2ray",
        "sing-box",
        "nekobox",
        "hiddify",
        "quantumult",
        "curl",
        "wget",
        "httpie",
    ]
    .iter()
    .any(|k| ua_l.contains(k));

    !is_proxy_client && ua_l.contains("mozilla/") && acc_l.contains("text/html")
}
