use anyhow::Result;
use serde_json::Value;

/// 解析 Clash / Mihomo YAML 订阅，原样保留所有协议与扩展字段（vless+reality, hy2, tuic, wireguard, anytls 等）
pub fn parse_clash_yaml(input: &str) -> Result<Vec<Value>> {
    let doc: Value = serde_yaml_ng::from_str(input)?;

    let list = match doc {
        Value::Object(ref map) => map.get("proxies").and_then(|v| v.as_array()),
        Value::Array(ref arr) => Some(arr),
        _ => None,
    };

    let Some(items) = list else {
        return Ok(Vec::new());
    };

    let mut nodes = Vec::with_capacity(items.len());
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let has_name = obj.get("name").and_then(|v| v.as_str()).is_some();
        let has_type = obj.get("type").and_then(|v| v.as_str()).is_some();
        let has_server = obj.get("server").and_then(|v| v.as_str()).is_some();
        if has_name && has_type && has_server {
            nodes.push(item.clone());
        }
    }

    Ok(nodes)
}
