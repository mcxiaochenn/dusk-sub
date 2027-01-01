pub mod loon;
pub mod mihomo;

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

use crate::models::SourceRow;

/// 合并所有启用机场的本地缓存快照：过滤非法节点 -> 单源/全局正则过滤 -> 可选去重 -> 加前缀 -> 重名消歧
pub fn build_merged_nodes(
    sources: &[SourceRow],
    global_exclude_regex: &str,
    dedup_enabled: bool,
    filter_invalid_enabled: bool,
) -> Vec<Value> {
    let global_re = if global_exclude_regex.trim().is_empty() {
        None
    } else {
        Regex::new(global_exclude_regex).ok()
    };

    let mut result = Vec::new();
    let mut seen_fingerprints: HashSet<String> = HashSet::new();
    let mut name_counts: HashMap<String, usize> = HashMap::new();

    for src in sources {
        if src.enabled == 0 {
            continue;
        }
        let nodes: Vec<Value> =
            serde_json::from_str(&src.cached_nodes_json).unwrap_or_default();
        let local_re = if src.exclude_regex.trim().is_empty() {
            None
        } else {
            Regex::new(&src.exclude_regex).ok()
        };

        for mut node in nodes {
            if filter_invalid_enabled && !is_valid_node(&node) {
                continue;
            }
            let Some(orig_name) = node.get("name").and_then(|v| v.as_str()).map(str::to_string) else {
                continue;
            };

            if let Some(re) = &local_re {
                if re.is_match(&orig_name) {
                    continue;
                }
            }
            if let Some(re) = &global_re {
                if re.is_match(&orig_name) {
                    continue;
                }
            }

            if dedup_enabled {
                let fp = node_fingerprint(&node);
                if !seen_fingerprints.insert(fp) {
                    continue;
                }
            }

            let prefixed = if src.prefix.is_empty() {
                orig_name
            } else {
                format!("{}{}", src.prefix, orig_name)
            };

            let final_name = {
                let entry = name_counts.entry(prefixed.clone()).or_insert(0);
                *entry += 1;
                if *entry == 1 {
                    prefixed
                } else {
                    format!("{prefixed} #{entry}")
                }
            };

            if let Some(obj) = node.as_object_mut() {
                obj.insert("name".into(), json!(final_name));
            }
            result.push(node);
        }
    }

    result
}

/// Sub-Store 同款非法节点过滤：拦截空地址、回环/占位 IP、非法端口及缺失关键鉴权字段的节点
pub fn is_valid_node(node: &Value) -> bool {
    let s = |k: &str| node.get(k).and_then(|v| v.as_str()).unwrap_or("").trim();
    let name = s("name");
    let ptype = s("type").to_ascii_lowercase();
    let server = s("server").to_ascii_lowercase();
    let port = node.get("port").and_then(|v| v.as_u64()).unwrap_or(0);

    if name.is_empty() || ptype.is_empty() || server.is_empty() {
        return false;
    }
    if port == 0 || port > 65535 {
        return false;
    }
    if matches!(
        server.as_str(),
        "127.0.0.1" | "0.0.0.0" | "::1" | "::" | "localhost" | "1.1.1.1" | "8.8.8.8"
    ) {
        return false;
    }

    match ptype.as_str() {
        "ss" | "ssr" => !s("cipher").is_empty() && !s("password").is_empty(),
        "vmess" | "vless" => !s("uuid").is_empty(),
        "trojan" | "hysteria2" | "anytls" => !s("password").is_empty(),
        "tuic" => !s("uuid").is_empty(),
        "snell" => !s("psk").is_empty(),
        "wireguard" => !s("private-key").is_empty() && !s("public-key").is_empty(),
        _ => true,
    }
}

fn node_fingerprint(node: &Value) -> String {
    let s = |k: &str| node.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let port = node
        .get("port")
        .and_then(|v| v.as_u64())
        .map(|n| n.to_string())
        .unwrap_or_default();
    let cred = if !s("uuid").is_empty() {
        s("uuid")
    } else if !s("password").is_empty() {
        s("password")
    } else {
        s("psk")
    };
    let sni = if !s("sni").is_empty() {
        s("sni")
    } else {
        s("servername")
    };
    format!("{}|{}|{}|{}|{}|{}", s("type"), s("server"), port, cred, sni, s("network"))
}
