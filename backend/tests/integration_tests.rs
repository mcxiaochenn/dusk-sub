use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use base64::{engine::general_purpose, Engine as _};
use dusk_sub_backend::{
    build_router,
    db::init_pool,
    fetcher::{build_http_client, pull_source},
    models::SourceRow,
    parser::parse_subscription,
    renderer::loon::render_loon_list,
    AppState,
};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

#[test]
fn parses_clash_yaml_and_renders_all_loon_protocols() {
    let yaml = r#"
proxies:
  - name: "HK SS"
    type: ss
    server: 1.2.3.4
    port: 8388
    cipher: aes-256-gcm
    password: secret
    udp: true
  - name: "JP Reality"
    type: vless
    server: 5.6.7.8
    port: 443
    uuid: 11111111-2222-3333-4444-555555555555
    tls: true
    flow: xtls-rprx-vision
    servername: www.kernel.org
    reality-opts:
      public-key: pubkey123
      short-id: abcd
    udp: true
  - name: "US Hy2"
    type: hysteria2
    server: hy2.example.com
    port: 443
    password: hy2pw
    sni: hy2.example.com
    skip-cert-verify: true
  - name: "SG TUIC"
    type: tuic
    server: tuic.example.com
    port: 443
    uuid: 11111111-2222-3333-4444-555555555555
    password: tp
    sni: tuic.example.com
  - name: "DE AnyTLS"
    type: anytls
    server: any.example.com
    port: 443
    password: apw
    sni: any.example.com
  - name: "WG Home"
    type: wireguard
    server: 9.9.9.9
    port: 51820
    ip: 10.0.0.2
    private-key: privk
    public-key: pubk
"#;

    let nodes = parse_subscription(yaml).expect("parse clash yaml");
    assert_eq!(nodes.len(), 6);

    let loon = render_loon_list(&nodes);
    assert!(loon.contains("HK SS = Shadowsocks,1.2.3.4,8388,aes-256-gcm,\"secret\",udp=true"));
    assert!(loon.contains("JP Reality = VLESS,5.6.7.8,443,\"11111111-2222-3333-4444-555555555555\",flow=xtls-rprx-vision"));
    assert!(loon.contains("public-key=\"pubkey123\""));
    assert!(loon.contains("US Hy2 = Hysteria2,hy2.example.com,443,\"hy2pw\""));
    assert!(loon.contains("SG TUIC = TUIC,tuic.example.com,443"));
    assert!(loon.contains("DE AnyTLS = AnyTLS,any.example.com,443,\"apw\""));
    assert!(loon.contains("WG Home = wireguard,interface-ip=10.0.0.2"));
}

#[test]
fn parses_base64_multi_protocol_uris() {
    let raw = [
        "ss://YWVzLTI1Ni1nY206cGFzcw@1.1.1.1:8388#SSNode",
        "trojan://tpw@tr.example.com:443?sni=tr.example.com#TrojanNode",
        "vless://11111111-2222-3333-4444-555555555555@vl.example.com:443?security=reality&pbk=PK&sid=01&sni=example.com&flow=xtls-rprx-vision#VLESSNode",
        "hy2://h2pw@h2.example.com:443?sni=h2.example.com&insecure=1#Hy2Node",
        "tuic://11111111-2222-3333-4444-555555555555:tpw@tu.example.com:443?sni=tu.example.com#TUICNode",
        "anytls://apw@any.example.com:443?sni=any.example.com#AnyNode",
    ]
    .join("\n");
    let b64 = general_purpose::STANDARD.encode(raw);
    let nodes = parse_subscription(&b64).expect("parse base64");
    assert_eq!(nodes.len(), 6);
}

#[tokio::test]
async fn atomic_fallback_preserves_cache_and_serves_subscriptions() {
    let pool = init_pool("sqlite://:memory:").await.unwrap();
    let http = build_http_client();
    let state = AppState {
        pool: pool.clone(),
        http: http.clone(),
        session_token: None,
    };
    let app = build_router(state);

    // 1. Create a manual source
    let create_req = Request::builder()
        .method("POST")
        .uri("/api/sources")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "ManualSub",
                "prefix": "[M] ",
                "fetch_mode": "manual",
                "enabled": true
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(create_req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let src: SourceRow = serde_json::from_slice(&body_bytes).unwrap();

    // 2. Pull with valid raw_content -> should cache 2 nodes
    let raw_yaml = r#"
proxies:
  - name: "JP 01"
    type: trojan
    server: jp.example.com
    port: 443
    password: pw1
  - name: "剩余流量 100GB"
    type: trojan
    server: 127.0.0.1
    port: 443
    password: pw2
"#;
    let res1 = pull_source(&pool, &http, &src, None, Some(raw_yaml)).await;
    assert!(res1.ok);
    assert_eq!(res1.node_count, 2);

    // 3. Subsequent failed pull (empty/invalid content) -> MUST preserve old cache!
    let src_after: SourceRow = sqlx::query_as("SELECT * FROM sources WHERE id = ?")
        .bind(src.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let res2 = pull_source(&pool, &http, &src_after, None, Some("invalid garbage")).await;
    assert!(!res2.ok);
    assert_eq!(res2.node_count, 2);

    let src_preserved: SourceRow = sqlx::query_as("SELECT * FROM sources WHERE id = ?")
        .bind(src.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(src_preserved.node_count, 2);
    assert!(src_preserved.cached_nodes_json.contains("JP 01"));

    // 4. Fetch sub_token & verify /sub/:token/mihomo.yaml and /sub/:token/loon.list
    let settings_req = Request::builder()
        .uri("/api/settings")
        .body(Body::empty())
        .unwrap();
    let s_resp = app.clone().oneshot(settings_req).await.unwrap();
    let s_bytes = s_resp.into_body().collect().await.unwrap().to_bytes();
    let s_json: serde_json::Value = serde_json::from_slice(&s_bytes).unwrap();
    let token = s_json["sub_token"].as_str().unwrap();

    let mihomo_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{token}/mihomo.yaml"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mihomo_resp.status(), StatusCode::OK);
    let mihomo_text = String::from_utf8(
        mihomo_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(mihomo_text.contains("[M] JP 01"));
    assert!(!mihomo_text.contains("剩余流量"));

    let loon_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/sub/{token}/loon.list"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(loon_resp.status(), StatusCode::OK);
    let loon_text = String::from_utf8(
        loon_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(loon_text.contains("[M] JP 01 = trojan,jp.example.com,443"));
}
