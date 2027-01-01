pub mod clash;
pub mod uri;

use anyhow::Result;
use base64::{engine::general_purpose, Engine as _};
use serde_json::Value;

/// 自动识别并解析订阅内容（Clash/Mihomo YAML、Base64 通用订阅、明文 URI 列表）
/// 统一输出为标准 mihomo proxy JSON 对象数组，完整保留扩展字段。
pub fn parse_subscription(raw: &str) -> Result<Vec<Value>> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // 1. 尝试按 Clash/Mihomo YAML 解析
    if let Ok(nodes) = clash::parse_clash_yaml(trimmed) {
        if !nodes.is_empty() {
            return Ok(nodes);
        }
    }

    // 2. 尝试明文 URI 列表
    let direct_uris = uri::parse_uri_lines(trimmed);
    if !direct_uris.is_empty() {
        return Ok(direct_uris);
    }

    // 3. 尝试 Base64 解码后再解析 URI 或 YAML
    if let Some(decoded) = decode_base64_flexible(trimmed) {
        if let Ok(nodes) = clash::parse_clash_yaml(&decoded) {
            if !nodes.is_empty() {
                return Ok(nodes);
            }
        }
        let decoded_uris = uri::parse_uri_lines(&decoded);
        if !decoded_uris.is_empty() {
            return Ok(decoded_uris);
        }
    }

    Ok(Vec::new())
}

pub fn decode_base64_flexible(input: &str) -> Option<String> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 8 {
        return None;
    }
    let engines = [
        &general_purpose::STANDARD,
        &general_purpose::STANDARD_NO_PAD,
        &general_purpose::URL_SAFE,
        &general_purpose::URL_SAFE_NO_PAD,
    ];
    for engine in engines {
        if let Ok(bytes) = engine.decode(&compact) {
            if let Ok(s) = String::from_utf8(bytes) {
                return Some(s);
            }
        }
    }
    // Try padding to multiple of 4
    let rem = compact.len() % 4;
    if rem != 0 {
        let mut padded = compact;
        for _ in 0..(4 - rem) {
            padded.push('=');
        }
        if let Ok(bytes) = general_purpose::STANDARD.decode(&padded) {
            if let Ok(s) = String::from_utf8(bytes) {
                return Some(s);
            }
        }
        if let Ok(bytes) = general_purpose::URL_SAFE.decode(&padded) {
            if let Ok(s) = String::from_utf8(bytes) {
                return Some(s);
            }
        }
    }
    None
}
