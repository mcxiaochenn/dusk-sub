use chrono::Utc;
use reqwest::Client;
use sqlx::SqlitePool;
use std::time::Duration;

use crate::models::{PullResult, SourceRow, TemplateRow};
use crate::parser::parse_subscription;

pub fn build_http_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(12))
        .build()
        .expect("failed to build reqwest client")
}

/// 原子拉取单个机场订阅：
/// - 仅在拉取成功且解析出 >=1 个有效节点时覆盖 cached_nodes_json；
/// - 任何错误（限流 429/403、超时、空内容）均保留上一次成功快照。
pub async fn pull_source(
    pool: &SqlitePool,
    client: &Client,
    src: &SourceRow,
    override_url: Option<&str>,
    raw_content: Option<&str>,
) -> PullResult {
    let now = Utc::now().to_rfc3339();

    let (body, userinfo) = if let Some(raw) = raw_content.filter(|s| !s.trim().is_empty()) {
        (raw.to_string(), src.sub_userinfo.clone())
    } else {
        let target_url = override_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| src.url.trim());

        if target_url.is_empty() {
            let msg = "未配置订阅链接".to_string();
            record_source_error(pool, src, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }

        let ua = if src.user_agent.trim().is_empty() {
            "clash.meta"
        } else {
            src.user_agent.trim()
        };

        let resp = match client.get(target_url).header("User-Agent", ua).send().await {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("请求失败: {e}");
                record_source_error(pool, src, &now, &msg).await;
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

        if !status.is_success() {
            let msg = format!("HTTP {}", status.as_u16());
            record_source_error(pool, src, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }

        match resp.text().await {
            Ok(t) => (t, ui_header),
            Err(e) => {
                let msg = format!("读取响应失败: {e}");
                record_source_error(pool, src, &now, &msg).await;
                return PullResult {
                    ok: false,
                    node_count: src.node_count as usize,
                    message: msg,
                };
            }
        }
    };

    let nodes = match parse_subscription(&body) {
        Ok(n) => n,
        Err(e) => {
            let msg = format!("解析失败: {e}");
            record_source_error(pool, src, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }
    };

    if nodes.is_empty() {
        let msg = "未解析出有效节点，已保留旧缓存".to_string();
        record_source_error(pool, src, &now, &msg).await;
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
            record_source_error(pool, src, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: src.node_count as usize,
                message: msg,
            };
        }
    };

    let count = nodes.len() as i64;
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

    insert_log(pool, "source", &src.name, "success", count, "更新成功", &now).await;

    PullResult {
        ok: true,
        node_count: nodes.len(),
        message: format!("已更新 {} 个节点", nodes.len()),
    }
}

/// 原子拉取远程模板：仅在 HTTP 200 且内容非空（mihomo 模板需为合法 YAML）时覆盖 cached_content
pub async fn pull_template(pool: &SqlitePool, client: &Client, tpl: &TemplateRow) -> PullResult {
    let now = Utc::now().to_rfc3339();
    if tpl.url.trim().is_empty() {
        let msg = "未配置模板链接".to_string();
        record_template_error(pool, tpl, &now, &msg).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    let resp = match client
        .get(tpl.url.trim())
        .header("User-Agent", "dusk-sub/0.1")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("请求失败: {e}");
            record_template_error(pool, tpl, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: 0,
                message: msg,
            };
        }
    };

    if !resp.status().is_success() {
        let msg = format!("HTTP {}", resp.status().as_u16());
        record_template_error(pool, tpl, &now, &msg).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

    let body = match resp.text().await {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => {
            let msg = "模板内容为空，已保留旧缓存".to_string();
            record_template_error(pool, tpl, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: 0,
                message: msg,
            };
        }
        Err(e) => {
            let msg = format!("读取响应失败: {e}");
            record_template_error(pool, tpl, &now, &msg).await;
            return PullResult {
                ok: false,
                node_count: 0,
                message: msg,
            };
        }
    };

    if tpl.kind == "mihomo" && serde_yaml_ng::from_str::<serde_json::Value>(&body).is_err() {
        let msg = "YAML 语法无效，已保留旧缓存".to_string();
        record_template_error(pool, tpl, &now, &msg).await;
        return PullResult {
            ok: false,
            node_count: 0,
            message: msg,
        };
    }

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

    insert_log(pool, "template", &tpl.name, "success", 0, "模板更新成功", &now).await;

    PullResult {
        ok: true,
        node_count: 0,
        message: "模板已更新".to_string(),
    }
}

async fn record_source_error(pool: &SqlitePool, src: &SourceRow, now: &str, msg: &str) {
    let _ = sqlx::query(
        "UPDATE sources SET last_attempt_at = ?, last_error = ?, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(msg)
    .bind(now)
    .bind(src.id)
    .execute(pool)
    .await;
    insert_log(pool, "source", &src.name, "error", src.node_count, msg, now).await;
}

async fn record_template_error(pool: &SqlitePool, tpl: &TemplateRow, now: &str, msg: &str) {
    let _ = sqlx::query(
        "UPDATE templates SET last_attempt_at = ?, last_error = ?, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(msg)
    .bind(now)
    .bind(tpl.id)
    .execute(pool)
    .await;
    insert_log(pool, "template", &tpl.name, "error", 0, msg, now).await;
}

async fn insert_log(
    pool: &SqlitePool,
    target_type: &str,
    target_name: &str,
    status: &str,
    node_count: i64,
    message: &str,
    now: &str,
) {
    let _ = sqlx::query(
        "INSERT INTO fetch_logs (target_type, target_name, status, node_count, message, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(target_type)
    .bind(target_name)
    .bind(status)
    .bind(node_count)
    .bind(message)
    .bind(now)
    .execute(pool)
    .await;

    // 仅保留最近 200 条日志
    let _ = sqlx::query(
        "DELETE FROM fetch_logs WHERE id NOT IN (SELECT id FROM fetch_logs ORDER BY id DESC LIMIT 200)",
    )
    .execute(pool)
    .await;
}
