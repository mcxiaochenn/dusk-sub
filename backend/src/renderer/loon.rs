use serde_json::Value;

/// 将标准 mihomo proxy JSON 渲染为 Loon 原生节点列表（覆盖 Loon 支持的全部主流协议）
pub fn render_loon_list(nodes: &[Value]) -> String {
    let mut lines = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let Some(line) = render_single_loon_node(node) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

fn str_field<'a>(node: &'a Value, key: &str) -> &'a str {
    node.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn bool_field(node: &Value, key: &str) -> bool {
    node.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn port_field(node: &Value) -> Option<u64> {
    node.get("port").and_then(|v| v.as_u64())
}

fn clean_name(name: &str) -> String {
    name.replace(['=', ',', '\r', '\n'], " ").trim().to_string()
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

fn render_single_loon_node(node: &Value) -> Option<String> {
    let name = clean_name(str_field(node, "name"));
    let ptype = str_field(node, "type").to_ascii_lowercase();
    let server = str_field(node, "server");
    let port = port_field(node)?;
    if name.is_empty() || server.is_empty() {
        return None;
    }

    let mut parts: Vec<String> = Vec::new();
    match ptype.as_str() {
        "ss" => {
            let cipher = str_field(node, "cipher");
            let password = str_field(node, "password");
            parts.push("Shadowsocks".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(cipher.into());
            parts.push(quote(password));
            if let Some(plugin) = node.get("plugin").and_then(|v| v.as_str()) {
                if let Some(opts) = node.get("plugin-opts").and_then(|v| v.as_object()) {
                    match plugin {
                        "obfs" => {
                            if let Some(m) = opts.get("mode").and_then(|v| v.as_str()) {
                                parts.push(format!("obfs-name={m}"));
                            }
                            if let Some(h) = opts.get("host").and_then(|v| v.as_str()) {
                                parts.push(format!("obfs-host={h}"));
                            }
                            if let Some(p) = opts.get("path").and_then(|v| v.as_str()) {
                                parts.push(format!("obfs-uri={p}"));
                            }
                        }
                        "shadow-tls" => {
                            if let Some(pw) = opts.get("password").and_then(|v| v.as_str()) {
                                parts.push(format!("shadow-tls-password={pw}"));
                            }
                            if let Some(h) = opts.get("host").and_then(|v| v.as_str()) {
                                parts.push(format!("shadow-tls-sni={h}"));
                            }
                            if let Some(ver) = opts.get("version").and_then(|v| v.as_u64()) {
                                parts.push(format!("shadow-tls-version={ver}"));
                            }
                        }
                        _ => {}
                    }
                }
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
            if bool_field(node, "tfo") {
                parts.push("fast-open=true".into());
            }
        }
        "ssr" => {
            parts.push("ShadowsocksR".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(str_field(node, "cipher").into());
            parts.push(quote(str_field(node, "password")));
            let proto = str_field(node, "protocol");
            if !proto.is_empty() {
                parts.push(format!("protocol={proto}"));
            }
            let pp = str_field(node, "protocol-param");
            if !pp.is_empty() {
                parts.push(format!("protocol-param={pp}"));
            }
            let obfs = str_field(node, "obfs");
            if !obfs.is_empty() {
                parts.push(format!("obfs={obfs}"));
            }
            let op = str_field(node, "obfs-param");
            if !op.is_empty() {
                parts.push(format!("obfs-param={op}"));
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        "vmess" => {
            let cipher = match str_field(node, "cipher") {
                "" => "auto",
                c => c,
            };
            parts.push("VMess".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(cipher.into());
            parts.push(quote(str_field(node, "uuid")));
            append_transport_and_tls(node, &mut parts, true);
            if let Some(aid) = node.get("alterId").and_then(|v| v.as_u64()) {
                if aid > 0 {
                    parts.push(format!("alterId={aid}"));
                }
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        "vless" => {
            parts.push("VLESS".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "uuid")));
            let flow = str_field(node, "flow");
            if !flow.is_empty() {
                parts.push(format!("flow={flow}"));
            }
            append_transport_and_tls(node, &mut parts, true);
            if let Some(ropts) = node.get("reality-opts").and_then(|v| v.as_object()) {
                if let Some(pbk) = ropts.get("public-key").and_then(|v| v.as_str()) {
                    parts.push(format!("public-key={}", quote(pbk)));
                }
                if let Some(sid) = ropts.get("short-id").and_then(|v| v.as_str()) {
                    if !sid.is_empty() {
                        parts.push(format!("short-id={sid}"));
                    }
                }
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        "trojan" => {
            parts.push("trojan".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "password")));
            append_transport_and_tls(node, &mut parts, false);
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        "hysteria2" => {
            parts.push("Hysteria2".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "password")));
            let sni = str_field(node, "sni");
            if !sni.is_empty() {
                parts.push(format!("sni={sni}"));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
            let obfs = str_field(node, "obfs");
            if !obfs.is_empty() {
                parts.push(format!("obfs={obfs}"));
            }
            let obfs_pw = str_field(node, "obfs-password");
            if !obfs_pw.is_empty() {
                parts.push(format!("obfs-password={obfs_pw}"));
            }
            parts.push("udp=true".into());
        }
        "hysteria" => {
            parts.push("Hysteria".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "auth-str")));
            let sni = str_field(node, "sni");
            if !sni.is_empty() {
                parts.push(format!("sni={sni}"));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
        }
        "tuic" => {
            parts.push("TUIC".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "uuid")));
            parts.push(quote(str_field(node, "password")));
            parts.push("version=5".into());
            let sni = str_field(node, "sni");
            if !sni.is_empty() {
                parts.push(format!("sni={sni}"));
            }
            let mode = str_field(node, "udp-relay-mode");
            if !mode.is_empty() {
                parts.push(format!("udp-relay-mode={mode}"));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
        }
        "wireguard" => {
            let ip = str_field(node, "ip");
            let priv_key = str_field(node, "private-key");
            let pub_key = str_field(node, "public-key");
            if ip.is_empty() || priv_key.is_empty() || pub_key.is_empty() {
                return None;
            }
            parts.push("wireguard".into());
            parts.push(format!("interface-ip={ip}"));
            parts.push(format!("private-key={}", quote(priv_key)));
            parts.push(format!(
                "peers=[{{public-key={},allowed-ips=\"0.0.0.0/0,::/0\",endpoint=\"{server}:{port}\"}}]",
                quote(pub_key)
            ));
            if let Some(mtu) = node.get("mtu").and_then(|v| v.as_u64()) {
                parts.push(format!("mtu={mtu}"));
            }
        }
        "socks5" => {
            let proto = if bool_field(node, "tls") {
                "SOCKS5-TLS"
            } else {
                "SOCKS5"
            };
            parts.push(proto.into());
            parts.push(server.into());
            parts.push(port.to_string());
            let user = str_field(node, "username");
            let pass = str_field(node, "password");
            if !user.is_empty() {
                parts.push(quote(user));
                parts.push(quote(pass));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        "http" => {
            let proto = if bool_field(node, "tls") {
                "HTTPS"
            } else {
                "HTTP"
            };
            parts.push(proto.into());
            parts.push(server.into());
            parts.push(port.to_string());
            let user = str_field(node, "username");
            let pass = str_field(node, "password");
            if !user.is_empty() {
                parts.push(quote(user));
                parts.push(quote(pass));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
        }
        "snell" => {
            parts.push("Snell".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "psk")));
            let ver = node.get("version").and_then(|v| v.as_u64()).unwrap_or(4);
            parts.push(format!("version={ver}"));
        }
        "anytls" => {
            parts.push("AnyTLS".into());
            parts.push(server.into());
            parts.push(port.to_string());
            parts.push(quote(str_field(node, "password")));
            let sni = str_field(node, "sni");
            if !sni.is_empty() {
                parts.push(format!("sni={sni}"));
            }
            if bool_field(node, "skip-cert-verify") {
                parts.push("skip-cert-verify=true".into());
            }
            if bool_field(node, "udp") {
                parts.push("udp=true".into());
            }
        }
        _ => return None,
    }

    Some(format!("{name} = {}", parts.join(",")))
}

fn append_transport_and_tls(node: &Value, parts: &mut Vec<String>, emit_over_tls: bool) {
    let net = str_field(node, "network");
    match net {
        "ws" => {
            parts.push("transport=ws".into());
            if let Some(ws) = node.get("ws-opts").and_then(|v| v.as_object()) {
                if let Some(p) = ws.get("path").and_then(|v| v.as_str()) {
                    if !p.is_empty() {
                        parts.push(format!("path={p}"));
                    }
                }
                if let Some(h) = ws
                    .get("headers")
                    .and_then(|v| v.get("Host"))
                    .and_then(|v| v.as_str())
                {
                    if !h.is_empty() {
                        parts.push(format!("host={h}"));
                    }
                }
            }
        }
        "grpc" => {
            parts.push("transport=grpc".into());
            if let Some(sn) = node
                .get("grpc-opts")
                .and_then(|v| v.get("grpc-service-name"))
                .and_then(|v| v.as_str())
            {
                if !sn.is_empty() {
                    parts.push(format!("grpc-service-name={sn}"));
                }
            }
        }
        "http" | "h2" => {
            parts.push("transport=http".into());
        }
        _ => {
            parts.push("transport=tcp".into());
        }
    }

    if emit_over_tls && bool_field(node, "tls") {
        parts.push("over-tls=true".into());
    }
    let sni = if !str_field(node, "servername").is_empty() {
        str_field(node, "servername")
    } else {
        str_field(node, "sni")
    };
    if !sni.is_empty() {
        parts.push(format!("tls-name={sni}"));
    }
    if bool_field(node, "skip-cert-verify") {
        parts.push("skip-cert-verify=true".into());
    }
}
