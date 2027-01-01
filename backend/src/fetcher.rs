use chrono::{Duration, Utc};
use reqwest::Client;
use sqlx::SqlitePool;
use std::time::{Duration as StdDuration, Instant};

use crate::models::{PullResult, SourceRow, TemplateRow};
use crate::parser::parse_subscription;

const MAX_DETAIL_BYTES: usize = 32 * 1024;

pub fn build_http_client() -> Client {
    Client::builder()
        .timeout(StdDuration::from_secs(30))
        .connect_timeout(StdDuration::from_secs(12))
        .build()
        .expect("failed to build reqwest client")
}

pub fn truncate_detail(raw: &str) -> String {
    if raw.len() <= MAX_DETAIL_BYTES {
        return raw.to_string();
    }
    let mut end = MAX_DETAIL_BYTES;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n\n... (已截断，原始长度 {} 字节)", &raw[..end], raw.len())
}

/// 原子拉取单个机场订阅：
/// - 仅在拉取成功且解析出 >=1 个有效节点时覆盖 cached_nodes_json；
/// - 任何错误（限流 429/403、超时、空内容）均保留上一次成功快照并记录原始响应体供排障。
pub async fn pull_source(
    pool: &SqlitePool,
    client: &Client,
    src: &SourceRow,
    override_url: Option<&str>,
    raw_content: Option<&str>,
) -> PullResult {
    let started = Instant::now();
    let now = Utc::now().to_rfc3339();

    let (body, userinfo, meta_header) = if let Some(raw) = raw_content.filter(|s| !s.trim().is_empty()) {
        (raw.to_string(), src.sub_userinfo.clone(), "source=raw_paste".to_string())
    } else {
        let target_url = override_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| src.url.trim());

        if target_url.is_empty() {
            let msg = "未配置订阅链接".to_string();
            let ms = started.elapsed().as_millis() as i64;
            record_source_error(pool, src, &now, "warn", &msg, "", ms).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }

        let ua = if src.user_agent.trim().is_empty() {
            "FlClash/v0.8.91 clash-verge Platform/windows"
        } else {
            src.user_agent.trim()
        };

        let resp = match client.get(target_url).header("User-Agent", ua).send().await {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("请求失败: {e}");
                let ms = started.elapsed().as_millis() as i64;
                record_source_error(
                    pool,
                    src,
                    &now,
                    "error",
                    &msg,
                    &format!("UA: {ua}\nError: {e:?}"),
                    ms,
                )
                .await;
                return PullResult {
                    ok: false,
                    node_count: src.node_count as usize,
                    message: msg,
                };
            }
        };

        let status = resp.status();
        let ui_header = resp
            .headers()
            .get("subscription-userinfo")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .unwrap_or_else(|| src.sub_userinfo.clone());
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-")
            .to_string();

        let resp_body = match resp.text().await {
            Ok(t) => t,
            Err(e) => {
                let msg = format!("读取响应失败: {e}");
                let ms = started.elapsed().as_millis() as i64;
                record_source_error(pool, src, &now, "error", &msg, &format!("{e:?}"), ms).await;
                return PullResult {
                    ok: false,
                    node_count: src.node_count as usize,
                    message: msg,
                };
            }
        };

        let meta = format!("HTTP {} | UA: {ua} | Content-Type: {content_type}", status.as_u16());
        if !status.is_success() {
            let msg = format!("HTTP {}", status.as_u16());
            let detail = truncate_detail(&format!("{meta}\n\n{resp_body}"));
            let ms = started.elapsed().as_millis() as i64;
            let level = if status.as_u16() == 429 { "warn" } else { "error" };
            record_source_error(pool, src, &now, level, &msg, &detail, ms).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }

        (resp_body, ui_header, meta)
    };

    let nodes = match parse_subscription(&body) {
        Ok(n) => n,
        Err(e) => {
            let msg = format!("解析失败: {e}");
            let detail = truncate_detail(&format!("{meta_header}\n\n{body}"));
            let ms = started.elapsed().as_millis() as i64;
            record_source_error(pool, src, &now, "error", &msg, &detail, ms).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }
    };

    if nodes.is_empty() {
        let msg = "未解析出有效节点，已保留旧缓存".to_string();
        let detail = truncate_detail(&format!("{meta_header}\n\n{body}"));
        let ms = started.elapsed().as_millis() as i64;
        record_source_error(pool, src, &now, "warn", &msg, &detail, ms).await;
        return PullResult {
            ok: false,
            node_count: src.node_count as usize,
            message: msg,
        };
    }

    let nodes_json = match serde_json::to_string(&nodes) {
        Ok(s) => s,
        Err(e) => {
            let msg = format!("序列化失败: {e}");
            let ms = started.elapsed().as_millis() as i64;
            record_source_error(pool, src, &now, "error", &msg, "", ms).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }
    };

    let count = nodes.len() as i64;
    let ms = started.elapsed().as_millis() as i64;
    let _ = sqlx::query(
        "UPDATE sources
         SET cached_nodes_json = ?, node_count = ?, sub_userinfo = ?,
             last_success_at = ?, last_attempt_at = ?, last_error = '', updated_at = ?
         WHERE id = ?",
    )
    .bind(&nodes_json)
    .bind(count)
    .bind(&userinfo)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .bind(src.id)
    .execute(pool)
    .await;

    let detail = truncate_detail(&format!("{meta_header}\n\n{body}"));
    insert_log(
        pool,
        "source",
        &src.name,
        "success",
        "info",
        count,
        &format!("更新成功（{} 节点，{}ms）", nodes.len(), ms),
        &detail,
        ms,
    )
    .await;

    PullResult {
        ok: true,
        node_count: nodes.len(),
        message: format!("已更新 {} 个节点", nodes.len()),
    }
}

pub async fn pull_template(pool: &SqlitePool, client: &Client, tpl: &TemplateRow) -> PullResult {
    let started = Instant::now();
    let now = Utc::now().to_rfc3339();
    if tpl.url.trim().is_empty() {
        let msg = "未配置模板链接".to_string();
        let ms = started.elapsed().as_millis() as i64;
        record_template_error(pool, tpl, &now, "warn", &msg, "", ms).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    let resp = match client
        .get(tpl.url.trim())
        .header("User-Agent", "dusk-sub/0.2")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("请求失败: {e}");
            let ms = started.elapsed().as_millis() as i64;
            record_template_error(pool, tpl, &now, "error", &msg, &format!("{e:?}"), ms).await;
            return PullResult {
                ok: false,
                node_count: 0,
                message: msg,
            };
        }
    };

    let status = resp.status();
    let body = match resp.text().await {
        Ok(t) => t,
        Err(e) => {
            let msg = format!("读取响应失败: {e}");
            let ms = started.elapsed().as_millis() as i64;
            record_template_error(pool, tpl, &now, "error", &msg, &format!("{e:?}"), ms).await;
            return PullResult {
                ok: false,
                node_count: 0,
                message: msg,
            };
        }
    };

    if !status.is_success() {
        let msg = format!("HTTP {}", status.as_u16());
        let ms = started.elapsed().as_millis() as i64;
        record_template_error(pool, tpl, &now, "error", &msg, &truncate_detail(&body), ms).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    if body.trim().is_empty() {
        let msg = "模板内容为空，已保留旧缓存".to_string();
        let ms = started.elapsed().as_millis() as i64;
        record_template_error(pool, tpl, &now, "warn", &msg, "", ms).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    if tpl.kind == "mihomo" && serde_yaml_ng::from_str::<serde_json::Value>(&body).is_err() {
        let msg = "YAML 语法无效，已保留旧缓存".to_string();
        let ms = started.elapsed().as_millis() as i64;
        record_template_error(pool, tpl, &now, "error", &msg, &truncate_detail(&body), ms).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    let ms = started.elapsed().as_millis() as i64;
    let _ = sqlx::query(
        "UPDATE templates
         SET cached_content = ?, last_success_at = ?, last_attempt_at = ?, last_error = '', updated_at = ?
         WHERE id = ?",
    )
    .bind(&body)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .bind(tpl.id)
    .execute(pool)
    .await;

    insert_log(
        pool,
        "template",
        &tpl.name,
        "success",
        "info",
        0,
        &format!("模板更新成功（{} 字节，{}ms）", body.len(), ms),
        &truncate_detail(&body),
        ms,
    )
    .await;

    PullResult {
        ok: true,
        node_count: 0,
        message: "模板已更新".to_string(),
    }
}

async fn record_source_error(
    pool: &SqlitePool,
    src: &SourceRow,
    now: &str,
    level: &str,
    msg: &str,
    detail: &str,
    duration_ms: i64,
) {
    let _ = sqlx::query(
        "UPDATE sources SET last_attempt_at = ?, last_error = ?, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(msg)
    .bind(now)
    .bind(src.id)
    .execute(pool)
    .await;
    insert_log(
        pool,
        "source",
        &src.name,
        "error",
        level,
        src.node_count,
        msg,
        detail,
        duration_ms,
    )
    .await;
}

async fn record_template_error(
    pool: &SqlitePool,
    tpl: &TemplateRow,
    now: &str,
    level: &str,
    msg: &str,
    detail: &str,
    duration_ms: i64,
) {
    let _ = sqlx::query(
        "UPDATE templates SET last_attempt_at = ?, last_error = ?, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(msg)
    .bind(now)
    .bind(tpl.id)
    .execute(pool)
    .await;
    insert_log(
        pool,
        "template",
        &tpl.name,
        "error",
        level,
        0,
        msg,
        detail,
        duration_ms,
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_log(
    pool: &SqlitePool,
    target_type: &str,
    target_name: &str,
    status: &str,
    level: &str,
    node_count: i64,
    message: &str,
    detail: &str,
    duration_ms: i64,
) {
    let now = Utc::now().to_rfc3339();
    let _ = sqlx::query(
        "INSERT INTO fetch_logs (target_type, target_name, status, level, node_count, message, detail, duration_ms, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(target_type)
    .bind(target_name)
    .bind(status)
    .bind(level)
    .bind(node_count)
    .bind(message)
    .bind(detail)
    .bind(duration_ms)
    .bind(&now)
    .execute(pool)
    .await;

    prune_logs(pool).await;
}

pub async fn prune_logs(pool: &SqlitePool) {
    let days: i64 = sqlx::query_scalar::<_, String>(
        "SELECT value FROM settings WHERE key = 'log_retention_days'",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .and_then(|s| s.parse().ok())
    .unwrap_or(7)
    .clamp(1, 365);

    let cutoff = (Utc::now() - Duration::days(days)).to_rfc3339();
    let _ = sqlx::query("DELETE FROM fetch_logs WHERE created_at < ?")
        .bind(&cutoff)
        .execute(pool)
        .await;

    // 兜底上限：最多保留 1000 条
    let _ = sqlx::query(
        "DELETE FROM fetch_logs WHERE id NOT IN (SELECT id FROM fetch_logs ORDER BY id DESC LIMIT 1000)",
    )
    .execute(pool)
    .await;
}
