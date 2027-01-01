use percent_encoding::percent_decode_str;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use url::Url;

use super::decode_base64_flexible;

/// 解析多行代理 URI（支持 ss/ssr/vmess/vless/trojan/hysteria/hysteria2/hy2/tuic/socks5/http/https/wireguard/anytls/snell）
pub fn parse_uri_lines(input: &str) -> Vec<Value> {
    let mut nodes = Vec::new();
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(node) = parse_single_uri(line) {
            nodes.push(node);
        }
    }
    nodes
}

pub fn parse_single_uri(line: &str) -> Option<Value> {
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("ss://") {
        parse_ss(line)
    } else if lower.starts_with("ssr://") {
        parse_ssr(line)
    } else if lower.starts_with("vmess://") {
        parse_vmess(line)
    } else if lower.starts_with("vless://") {
        parse_vless(line)
    } else if lower.starts_with("trojan://") {
        parse_trojan(line)
    } else if lower.starts_with("hysteria2://") || lower.starts_with("hy2://") {
        parse_hysteria2(line)
    } else if lower.starts_with("hysteria://") {
        parse_hysteria(line)
    } else if lower.starts_with("tuic://") {
        parse_tuic(line)
    } else if lower.starts_with("socks5://")
        || lower.starts_with("socks://")
        || lower.starts_with("socks5+tls://")
    {
        parse_socks5(line)
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        parse_http_proxy(line)
    } else if lower.starts_with("wireguard://") || lower.starts_with("wg://") {
        parse_wireguard(line)
    } else if lower.starts_with("anytls://") {
        parse_anytls(line)
    } else if lower.starts_with("snell://") {
        parse_snell(line)
    } else {
        None
    }
}

fn pct_decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

fn query_map(u: &Url) -> HashMap<String, String> {
    u.query_pairs()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into_owned()))
        .collect()
}

fn bool_param(q: &HashMap<String, String>, keys: &[&str]) -> bool {
    for k in keys {
        if let Some(v) = q.get(*k) {
            let vl = v.to_ascii_lowercase();
            if vl == "1" || vl == "true" || vl == "yes" {
                return true;
            }
        }
    }
    false
}

fn parse_ss(line: &str) -> Option<Value> {
    let rest = &line[5..];
    let (main_part, fragment) = match rest.split_once('#') {
        Some((a, b)) => (a, pct_decode(b)),
        None => (rest, String::new()),
    };

    let (authority_part, query_part) = match main_part.split_once('?') {
        Some((a, b)) => (a, Some(b)),
        None => (main_part, None),
    };

    let (cipher, password, server, port): (String, String, String, u16) =
        if let Some((userinfo, hostport)) = authority_part.split_once('@') {
            let decoded_ui = decode_base64_flexible(userinfo).unwrap_or_else(|| pct_decode(userinfo));
            let (c, p) = decoded_ui.split_once(':')?;
            let (h, po) = split_host_port(hostport)?;
            (c.to_string(), p.to_string(), h, po)
        } else {
            let decoded = decode_base64_flexible(authority_part)?;
            let (userinfo, hostport) = decoded.split_once('@')?;
            let (c, p) = userinfo.split_once(':')?;
            let (h, po) = split_host_port(hostport)?;
            (c.to_string(), p.to_string(), h, po)
        };

    let name = if fragment.is_empty() {
        format!("{server}:{port}")
    } else {
        fragment
    };

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("ss"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("cipher".into(), json!(cipher));
    obj.insert("password".into(), json!(password));
    obj.insert("udp".into(), json!(true));

    if let Some(qs) = query_part {
        if let Ok(fake_url) = Url::parse(&format!("http://dummy/?{qs}")) {
            let q = query_map(&fake_url);
            if let Some(plugin_raw) = q.get("plugin") {
                let plugin_str = pct_decode(plugin_raw);
                let mut parts = plugin_str.split(';');
                if let Some(pname) = parts.next() {
                    let mut opts = Map::new();
                    for kv in parts {
                        if let Some((k, v)) = kv.split_once('=') {
                            match k {
                                "obfs" => {
                                    opts.insert("mode".into(), json!(v));
                                }
                                "obfs-host" | "host" => {
                                    opts.insert("host".into(), json!(v));
                                }
                                "obfs-uri" | "path" => {
                                    opts.insert("path".into(), json!(v));
                                }
                                "tls" => {
                                    opts.insert("tls".into(), json!(true));
                                }
                                _ => {
                                    opts.insert(k.into(), json!(v));
                                }
                            }
                        } else if kv == "tls" {
                            opts.insert("tls".into(), json!(true));
                        }
                    }
                    let mapped = match pname {
                        "obfs-local" | "simple-obfs" => "obfs",
                        other => other,
                    };
                    obj.insert("plugin".into(), json!(mapped));
                    if !opts.is_empty() {
                        obj.insert("plugin-opts".into(), Value::Object(opts));
                    }
                }
            }
        }
    }

    Some(Value::Object(obj))
}

fn parse_ssr(line: &str) -> Option<Value> {
    let decoded = decode_base64_flexible(&line[6..])?;
    let (main_part, query_part) = match decoded.split_once("/?") {
        Some((a, b)) => (a, Some(b)),
        None => (decoded.as_str(), None),
    };
    let parts: Vec<&str> = main_part.split(':').collect();
    if parts.len() < 6 {
        return None;
    }
    let server = parts[0].to_string();
    let port: u16 = parts[1].parse().ok()?;
    let protocol = parts[2].to_string();
    let cipher = parts[3].to_string();
    let obfs = parts[4].to_string();
    let password = decode_base64_flexible(parts[5]).unwrap_or_else(|| parts[5].to_string());

    let mut name = format!("{server}:{port}");
    let mut protocol_param = String::new();
    let mut obfs_param = String::new();

    if let Some(qs) = query_part {
        for kv in qs.split('&') {
            if let Some((k, v)) = kv.split_once('=') {
                let val = decode_base64_flexible(v).unwrap_or_else(|| v.to_string());
                match k {
                    "remarks" if !val.is_empty() => name = val,
                    "protoparam" => protocol_param = val,
                    "obfsparam" => obfs_param = val,
                    _ => {}
                }
            }
        }
    }

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("ssr"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("cipher".into(), json!(cipher));
    obj.insert("password".into(), json!(password));
    obj.insert("protocol".into(), json!(protocol));
    obj.insert("obfs".into(), json!(obfs));
    if !protocol_param.is_empty() {
        obj.insert("protocol-param".into(), json!(protocol_param));
    }
    if !obfs_param.is_empty() {
        obj.insert("obfs-param".into(), json!(obfs_param));
    }
    obj.insert("udp".into(), json!(true));
    Some(Value::Object(obj))
}

fn parse_vmess(line: &str) -> Option<Value> {
    let decoded = decode_base64_flexible(&line[8..])?;
    let v: Value = serde_json::from_str(&decoded).ok()?;
    let m = v.as_object()?;

    let server = m.get("add")?.as_str()?.to_string();
    let port: u16 = match m.get("port")? {
        Value::Number(n) => n.as_u64()? as u16,
        Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    let uuid = m.get("id")?.as_str()?.to_string();
    let alter_id: u64 = match m.get("aid") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    };
    let name = m
        .get("ps")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{server}:{port}"));
    let cipher = m
        .get("scy")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("auto");
    let net = m.get("net").and_then(|x| x.as_str()).unwrap_or("tcp");
    let tls = m
        .get("tls")
        .and_then(|x| x.as_str())
        .map(|s| s.eq_ignore_ascii_case("tls"))
        .unwrap_or(false);
    let sni = m.get("sni").and_then(|x| x.as_str()).unwrap_or("");
    let host = m.get("host").and_then(|x| x.as_str()).unwrap_or("");
    let path = m.get("path").and_then(|x| x.as_str()).unwrap_or("");

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("vmess"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("uuid".into(), json!(uuid));
    obj.insert("alterId".into(), json!(alter_id));
    obj.insert("cipher".into(), json!(cipher));
    obj.insert("udp".into(), json!(true));
    if tls {
        obj.insert("tls".into(), json!(true));
        let servername = if !sni.is_empty() { sni } else { host };
        if !servername.is_empty() {
            obj.insert("servername".into(), json!(servername));
        }
    }
    if net != "tcp" && !net.is_empty() {
        obj.insert("network".into(), json!(net));
        if net == "ws" {
            let mut ws_opts = Map::new();
            if !path.is_empty() {
                ws_opts.insert("path".into(), json!(path));
            }
            if !host.is_empty() {
                ws_opts.insert("headers".into(), json!({ "Host": host }));
            }
            if !ws_opts.is_empty() {
                obj.insert("ws-opts".into(), Value::Object(ws_opts));
            }
        } else if net == "grpc" && !path.is_empty() {
            obj.insert("grpc-opts".into(), json!({ "grpc-service-name": path }));
        }
    }
    Some(Value::Object(obj))
}

fn parse_vless(line: &str) -> Option<Value> {
    let u = Url::parse(line).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let uuid = pct_decode(u.username());
    if uuid.is_empty() {
        return None;
    }
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("vless"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("uuid".into(), json!(uuid));
    obj.insert("udp".into(), json!(true));

    let security = q.get("security").map(|s| s.as_str()).unwrap_or("");
    if security == "tls" || security == "reality" {
        obj.insert("tls".into(), json!(true));
    }
    if let Some(sni) = q.get("sni").filter(|s| !s.is_empty()) {
        obj.insert("servername".into(), json!(sni));
    }
    if let Some(flow) = q.get("flow").filter(|s| !s.is_empty()) {
        obj.insert("flow".into(), json!(flow));
    }
    if let Some(fp) = q.get("fp").filter(|s| !s.is_empty()) {
        obj.insert("client-fingerprint".into(), json!(fp));
    }
    if bool_param(&q, &["allowinsecure", "insecure", "skip-cert-verify"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    if security == "reality" {
        let mut ropts = Map::new();
        if let Some(pbk) = q.get("pbk").filter(|s| !s.is_empty()) {
            ropts.insert("public-key".into(), json!(pbk));
        }
        if let Some(sid) = q.get("sid") {
            ropts.insert("short-id".into(), json!(sid));
        }
        if !ropts.is_empty() {
            obj.insert("reality-opts".into(), Value::Object(ropts));
        }
    }

    let net = q.get("type").map(|s| s.as_str()).unwrap_or("tcp");
    if net != "tcp" && !net.is_empty() {
        obj.insert("network".into(), json!(net));
        if net == "ws" {
            let mut ws = Map::new();
            if let Some(p) = q.get("path").filter(|s| !s.is_empty()) {
                ws.insert("path".into(), json!(p));
            }
            if let Some(h) = q.get("host").filter(|s| !s.is_empty()) {
                ws.insert("headers".into(), json!({ "Host": h }));
            }
            if !ws.is_empty() {
                obj.insert("ws-opts".into(), Value::Object(ws));
            }
        } else if net == "grpc" {
            if let Some(sn) = q.get("servicename").filter(|s| !s.is_empty()) {
                obj.insert("grpc-opts".into(), json!({ "grpc-service-name": sn }));
            }
        }
    }
    if let Some(alpn) = q.get("alpn").filter(|s| !s.is_empty()) {
        let list: Vec<&str> = alpn.split(',').filter(|s| !s.is_empty()).collect();
        if !list.is_empty() {
            obj.insert("alpn".into(), json!(list));
        }
    }

    Some(Value::Object(obj))
}

fn parse_trojan(line: &str) -> Option<Value> {
    let u = Url::parse(line).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let password = pct_decode(u.username());
    if password.is_empty() {
        return None;
    }
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("trojan"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("password".into(), json!(password));
    obj.insert("udp".into(), json!(true));

    if let Some(sni) = q.get("sni").or_else(|| q.get("peer")).filter(|s| !s.is_empty()) {
        obj.insert("sni".into(), json!(sni));
    }
    if bool_param(&q, &["allowinsecure", "insecure", "skip-cert-verify"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    if let Some(fp) = q.get("fp").filter(|s| !s.is_empty()) {
        obj.insert("client-fingerprint".into(), json!(fp));
    }
    let net = q.get("type").map(|s| s.as_str()).unwrap_or("tcp");
    if net == "ws" {
        obj.insert("network".into(), json!("ws"));
        let mut ws = Map::new();
        if let Some(p) = q.get("path").filter(|s| !s.is_empty()) {
            ws.insert("path".into(), json!(p));
        }
        if let Some(h) = q.get("host").filter(|s| !s.is_empty()) {
            ws.insert("headers".into(), json!({ "Host": h }));
        }
        if !ws.is_empty() {
            obj.insert("ws-opts".into(), Value::Object(ws));
        }
    } else if net == "grpc" {
        obj.insert("network".into(), json!("grpc"));
        if let Some(sn) = q.get("servicename").filter(|s| !s.is_empty()) {
            obj.insert("grpc-opts".into(), json!({ "grpc-service-name": sn }));
        }
    }

    Some(Value::Object(obj))
}

fn parse_hysteria2(line: &str) -> Option<Value> {
    let normalized = if line.to_ascii_lowercase().starts_with("hy2://") {
        format!("hysteria2://{}", &line[6..])
    } else {
        line.to_string()
    };
    let u = Url::parse(&normalized).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let password = pct_decode(u.username());
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("hysteria2"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("password".into(), json!(password));
    if let Some(sni) = q.get("sni").filter(|s| !s.is_empty()) {
        obj.insert("sni".into(), json!(sni));
    }
    if bool_param(&q, &["insecure", "allowinsecure", "skip-cert-verify"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    if let Some(obfs) = q.get("obfs").filter(|s| !s.is_empty()) {
        obj.insert("obfs".into(), json!(obfs));
    }
    if let Some(obfs_pw) = q.get("obfs-password").filter(|s| !s.is_empty()) {
        obj.insert("obfs-password".into(), json!(obfs_pw));
    }
    if let Some(mport) = q.get("mport").filter(|s| !s.is_empty()) {
        obj.insert("ports".into(), json!(mport));
    }
    Some(Value::Object(obj))
}

fn parse_hysteria(line: &str) -> Option<Value> {
    let u = Url::parse(line).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("hysteria"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    if let Some(auth) = q.get("auth").filter(|s| !s.is_empty()) {
        obj.insert("auth-str".into(), json!(auth));
    }
    if let Some(sni) = q.get("peer").or_else(|| q.get("sni")).filter(|s| !s.is_empty()) {
        obj.insert("sni".into(), json!(sni));
    }
    if let Some(up) = q.get("upmbps").filter(|s| !s.is_empty()) {
        obj.insert("up".into(), json!(format!("{up} Mbps")));
    }
    if let Some(down) = q.get("downmbps").filter(|s| !s.is_empty()) {
        obj.insert("down".into(), json!(format!("{down} Mbps")));
    }
    if let Some(alpn) = q.get("alpn").filter(|s| !s.is_empty()) {
        obj.insert("alpn".into(), json!([alpn]));
    }
    if bool_param(&q, &["insecure", "allowinsecure"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    Some(Value::Object(obj))
}

fn parse_tuic(line: &str) -> Option<Value> {
    let u = Url::parse(line).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let uuid = pct_decode(u.username());
    let password = u.password().map(pct_decode).unwrap_or_default();
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("tuic"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("uuid".into(), json!(uuid));
    obj.insert("password".into(), json!(password));
    if let Some(sni) = q.get("sni").filter(|s| !s.is_empty()) {
        obj.insert("sni".into(), json!(sni));
    }
    if let Some(cc) = q.get("congestion_control").filter(|s| !s.is_empty()) {
        obj.insert("congestion-controller".into(), json!(cc));
    }
    if let Some(mode) = q.get("udp_relay_mode").filter(|s| !s.is_empty()) {
        obj.insert("udp-relay-mode".into(), json!(mode));
    }
    if let Some(alpn) = q.get("alpn").filter(|s| !s.is_empty()) {
        let list: Vec<&str> = alpn.split(',').filter(|s| !s.is_empty()).collect();
        obj.insert("alpn".into(), json!(list));
    }
    if bool_param(&q, &["allow_insecure", "insecure", "skip-cert-verify"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    Some(Value::Object(obj))
}

fn parse_socks5(line: &str) -> Option<Value> {
    let tls = line.to_ascii_lowercase().starts_with("socks5+tls://");
    let normalized = line
        .replacen("socks5+tls://", "http://", 1)
        .replacen("socks5://", "http://", 1)
        .replacen("socks://", "http://", 1);
    let u = Url::parse(&normalized).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(1080);
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("socks5"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    if !u.username().is_empty() {
        obj.insert("username".into(), json!(pct_decode(u.username())));
    }
    if let Some(pw) = u.password() {
        obj.insert("password".into(), json!(pct_decode(pw)));
    }
    if tls {
        obj.insert("tls".into(), json!(true));
    }
    obj.insert("udp".into(), json!(true));
    Some(Value::Object(obj))
}

fn parse_http_proxy(line: &str) -> Option<Value> {
    let tls = line.to_ascii_lowercase().starts_with("https://");
    let u = Url::parse(line).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(if tls { 443 } else { 80 });
    // Avoid misidentifying plain web links as proxies unless they have credentials or a fragment
    if u.username().is_empty() && u.fragment().is_none() {
        return None;
    }
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("http"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    if !u.username().is_empty() {
        obj.insert("username".into(), json!(pct_decode(u.username())));
    }
    if let Some(pw) = u.password() {
        obj.insert("password".into(), json!(pct_decode(pw)));
    }
    if tls {
        obj.insert("tls".into(), json!(true));
    }
    Some(Value::Object(obj))
}

fn parse_wireguard(line: &str) -> Option<Value> {
    let normalized = line
        .replacen("wireguard://", "http://", 1)
        .replacen("wg://", "http://", 1);
    let u = Url::parse(&normalized).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(51820);
    let private_key = pct_decode(u.username());
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("wireguard"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("private-key".into(), json!(private_key));
    if let Some(pk) = q.get("publickey").or_else(|| q.get("public-key")) {
        obj.insert("public-key".into(), json!(pk));
    }
    if let Some(addr) = q.get("address") {
        let ip = addr.split(',').next().unwrap_or(addr).split('/').next().unwrap_or(addr);
        obj.insert("ip".into(), json!(ip));
    }
    if let Some(mtu) = q.get("mtu").and_then(|s| s.parse::<u64>().ok()) {
        obj.insert("mtu".into(), json!(mtu));
    }
    obj.insert("udp".into(), json!(true));
    Some(Value::Object(obj))
}

fn parse_anytls(line: &str) -> Option<Value> {
    let normalized = line.replacen("anytls://", "http://", 1);
    let u = Url::parse(&normalized).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let password = pct_decode(u.username());
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("anytls"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("password".into(), json!(password));
    if let Some(sni) = q.get("sni").filter(|s| !s.is_empty()) {
        obj.insert("sni".into(), json!(sni));
    }
    if bool_param(&q, &["insecure", "allowinsecure", "skip-cert-verify"]) {
        obj.insert("skip-cert-verify".into(), json!(true));
    }
    obj.insert("udp".into(), json!(true));
    Some(Value::Object(obj))
}

fn parse_snell(line: &str) -> Option<Value> {
    let normalized = line.replacen("snell://", "http://", 1);
    let u = Url::parse(&normalized).ok()?;
    let server = u.host_str()?.to_string();
    let port = u.port().unwrap_or(443);
    let psk = pct_decode(u.username());
    let name = u
        .fragment()
        .map(pct_decode)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{server}:{port}"));
    let q = query_map(&u);

    let mut obj = Map::new();
    obj.insert("name".into(), json!(name));
    obj.insert("type".into(), json!("snell"));
    obj.insert("server".into(), json!(server));
    obj.insert("port".into(), json!(port));
    obj.insert("psk".into(), json!(psk));
    let version = q.get("version").and_then(|s| s.parse::<u64>().ok()).unwrap_or(4);
    obj.insert("version".into(), json!(version));
    Some(Value::Object(obj))
}

fn split_host_port(hostport: &str) -> Option<(String, u16)> {
    let clean = hostport.trim_end_matches('/');
    if clean.starts_with('[') {
        let end = clean.find(']')?;
        let host = clean[1..end].to_string();
        let port = clean[end + 2..].parse().ok()?;
        Some((host, port))
    } else {
        let (h, p) = clean.rsplit_once(':')?;
        Some((h.to_string(), p.parse().ok()?))
    }
}
