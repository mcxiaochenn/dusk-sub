use anyhow::Result;
use serde_json::{json, Map, Value};

/// 将合并后的节点数组注入缓存的 Mihomo YAML 模板（若模板为空则使用内置最小兜底模板）
pub fn render_mihomo_config(template_yaml: &str, nodes: &[Value]) -> Result<String> {
    let mut doc: Value = if template_yaml.trim().is_empty() {
        default_fallback_template()
    } else {
        serde_yaml_ng::from_str(template_yaml).unwrap_or_else(|_| default_fallback_template())
    };

    if let Some(obj) = doc.as_object_mut() {
        obj.insert("proxies".into(), Value::Array(nodes.to_vec()));
        // 避免模板误留示例 proxy-providers 导致客户端报错
        obj.remove("proxy-providers");
    }

    Ok(serde_yaml_ng::to_string(&doc)?)
}

/// 仅输出纯 proxies 列表（供 mihomo proxy-providers 消费）
pub fn render_proxies_only(nodes: &[Value]) -> Result<String> {
    let mut map = Map::new();
    map.insert("proxies".into(), Value::Array(nodes.to_vec()));
    Ok(serde_yaml_ng::to_string(&Value::Object(map))?)
}

fn default_fallback_template() -> Value {
    json!({
        "mixed-port": 7890,
        "allow-lan": true,
        "mode": "rule",
        "log-level": "info",
        "proxies": [],
        "proxy-groups": [
            {
                "name": "节点选择",
                "type": "select",
                "include-all": true,
                "proxies": ["DIRECT"]
            }
        ],
        "rules": [
            "GEOIP,LAN,DIRECT,no-resolve",
            "GEOIP,CN,DIRECT",
            "MATCH,节点选择"
        ]
    })
}
