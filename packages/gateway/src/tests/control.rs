//! Section 12 control API: who may call it, request rules and reply shapes.

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;

use super::*;

#[tokio::test]
async fn only_the_local_cli_gets_in() {
    let gw = Gateway::start().await;
    let port = gw.state.control_port;
    let host = format!("127.0.0.1:{port}");
    let auth = format!("Bearer {}", gw.state.control_token);
    type Headers<'a> = &'a [(&'a str, &'a str)];
    let cases: [(Headers, u16, &str); 7] = [
        (&[("Host", &host)], 401, "unauthorized"),
        (
            &[("Host", &host), ("Authorization", "Bearer nope")],
            401,
            "unauthorized",
        ),
        (
            &[("Host", &host), ("Authorization", &gw.state.control_token)],
            401,
            "unauthorized",
        ),
        (
            &[
                ("Host", &host),
                ("Authorization", &auth),
                ("Origin", "http://127.0.0.1"),
            ],
            403,
            "forbidden",
        ),
        (
            &[("Host", "evil.example"), ("Authorization", &auth)],
            403,
            "forbidden",
        ),
        (
            &[
                ("Host", "127.0.0.1.evil.example:80"),
                ("Authorization", &auth),
            ],
            403,
            "forbidden",
        ),
        (&[("Authorization", &auth)], 403, "forbidden"),
    ];
    for (headers, status, code) in cases {
        let (got, body) = http(port, "GET", "/v1/status", headers, None).await;
        assert_eq!(
            (got, body["error"]["code"].as_str()),
            (status, Some(code)),
            "{headers:?}"
        );
        assert!(body["error"]["message"].is_string());
    }
    let (got, _) = http(
        port,
        "GET",
        "/v1/status",
        &[("Host", "localhost"), ("Authorization", &auth)],
        None,
    )
    .await;
    assert_eq!(got, 200);
}

#[tokio::test]
async fn status_shape_holds_no_secrets() {
    let gw = Gateway::start().await;
    let status = gw.status().await;
    let keys: Vec<&str> = status
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "pid",
            "version",
            "gatewayId",
            "name",
            "publicKey",
            "port",
            "bind",
            "startedAt",
            "addresses",
            "tunnel",
            "pairing",
            "devices",
            "sessions"
        ]
    );
    assert_eq!(status["pid"], std::process::id());
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(status["port"], gw.state.port);
    assert_eq!(status["bind"], "127.0.0.1");
    assert_eq!(status["startedAt"], gw.state.started_at.as_str());
    assert_eq!(
        status["tunnel"],
        json!({ "status": "off", "url": null, "error": null, "enabled": false })
    );
    let parsed: crate::GatewayStatus = serde_json::from_value(status.clone()).unwrap();
    assert_eq!(parsed.name, "Test Gateway");

    let identity: Value =
        serde_json::from_slice(&std::fs::read(gw.data_dir.join("identity.json")).unwrap()).unwrap();
    let text = status.to_string();
    assert!(!text.contains(identity["privateKey"].as_str().unwrap()));
    assert!(!text.contains(&gw.state.control_token));
    gw.open_pairing("owner").await;
    let text = gw.status().await.to_string();
    assert!(!text.contains("code"), "no pairing code in status: {text}");
}

#[tokio::test]
async fn routing_methods_and_bodies() {
    let gw = Gateway::start().await;
    let cases = [
        ("DELETE", "/v1/status", None, 405, "method_not_allowed"),
        ("GET", "/v1/pairing", None, 405, "method_not_allowed"),
        ("POST", "/v1/devices", None, 405, "method_not_allowed"),
        ("GET", "/v1/nope", None, 404, "not_found"),
        ("GET", "/v2/status", None, 404, "not_found"),
        ("GET", "/v1/status/", None, 404, "not_found"),
        ("GET", "/v1/pairing/bogus", None, 404, "not_found"),
        ("GET", "/v1/pairing/pw_unknown", None, 404, "not_found"),
        (
            "DELETE",
            "/v1/devices/dev_AAAAAAAAAAAA",
            None,
            404,
            "not_found",
        ),
        (
            "PATCH",
            "/v1/devices/dev_short",
            Some(json!({ "name": "x" })),
            404,
            "not_found",
        ),
        (
            "POST",
            "/v1/pairing",
            Some(json!({ "role": "admin" })),
            400,
            "bad_request",
        ),
        (
            "POST",
            "/v1/pairing",
            Some(json!({ "role": "owner", "x": 1 })),
            400,
            "bad_request",
        ),
        (
            "POST",
            "/v1/pairing",
            Some(json!(["owner"])),
            400,
            "bad_request",
        ),
        (
            "PUT",
            "/v1/tunnel",
            Some(json!({ "enabled": "yes" })),
            400,
            "bad_request",
        ),
        (
            "POST",
            "/v1/stop",
            Some(json!({ "now": true })),
            400,
            "bad_request",
        ),
    ];
    for (method, path, body, status, code) in cases {
        let (got, reply) = gw.control(method, path, body).await;
        assert_eq!(
            (got, reply["error"]["code"].as_str()),
            (status, Some(code)),
            "{method} {path}: {reply}"
        );
    }

    let port = gw.state.control_port;
    let host = format!("127.0.0.1:{port}");
    let auth = format!("Bearer {}", gw.state.control_token);
    let headers = [("Host", host.as_str()), ("Authorization", auth.as_str())];
    let (got, _) = http(
        port,
        "POST",
        "/v1/pairing",
        &headers,
        Some(r#"{"role":"owner"}"#),
    )
    .await;
    assert_eq!(got, 400, "a body needs application/json");
    let big = format!(r#"{{"role":"{}"}}"#, "x".repeat(5000));
    let json_headers = [headers[0], headers[1], ("Content-Type", "application/json")];
    let (got, reply) = http(port, "POST", "/v1/pairing", &json_headers, Some(&big)).await;
    assert_eq!(
        (got, reply["error"]["code"].as_str()),
        (413, Some("payload_too_large"))
    );
    // No body means defaults.
    let (got, ticket) = http(port, "POST", "/v1/pairing", &headers, None).await;
    assert_eq!((got, ticket["role"].as_str()), (200, Some("owner")));
    let parsed: crate::PairingTicket = serde_json::from_value(ticket).unwrap();
    assert_eq!(parsed.code.len(), 8);
}

#[tokio::test]
async fn pairing_needs_an_address() {
    let gw = Gateway::start_with(|o, _| o.hosts.clear()).await;
    let (code, body) = gw.control("POST", "/v1/pairing", None).await;
    assert_eq!(
        (code, body["error"]["code"].as_str()),
        (409, Some("no_addresses"))
    );
    assert_eq!(gw.status().await["pairing"]["open"], false);
}

#[tokio::test]
async fn windows_cancel_and_long_polls_are_bounded() {
    let gw = Gateway::start().await;
    let first = gw.open_pairing("owner").await;
    let second = gw.open_pairing("viewer").await;
    let path = |t: &Value| format!("/v1/pairing/{}", t["windowId"].as_str().unwrap());
    let (_, body) = gw.control("GET", &path(&first), None).await;
    assert_eq!(
        body,
        json!({ "status": { "state": "cancelled" } }),
        "a new window replaces the old"
    );
    let (_, body) = gw.control("GET", &path(&second), None).await;
    assert_eq!(body["status"]["state"], "open");
    assert_eq!(body["status"]["expiresAt"], second["expiresAt"]);
    let status = gw.status().await;
    assert_eq!(status["pairing"]["role"], "viewer");

    for bad in ["abc", "", "1234567", "-1"] {
        let (code, _) = gw
            .control("GET", &format!("{}?wait={bad}", path(&second)), None)
            .await;
        assert_eq!(code, 400, "wait={bad}");
    }

    let mut polls = Vec::new();
    for _ in 0..17 {
        let (port, token, p) = (
            gw.state.control_port,
            gw.state.control_token.clone(),
            path(&second),
        );
        polls.push(tokio::spawn(async move {
            let auth = format!("Bearer {token}");
            let host = format!("127.0.0.1:{port}");
            http(
                port,
                "GET",
                &format!("{p}?wait=60000"),
                &[("Host", &host), ("Authorization", &auth)],
                None,
            )
            .await
        }));
    }
    // Exactly one of 17 concurrent waiters is refused at once.
    eventually("a refused waiter", || {
        polls.iter().any(|p| p.is_finished()).then_some(())
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(polls.iter().filter(|p| p.is_finished()).count(), 1);

    let (code, body) = gw.control("DELETE", &path(&second), None).await;
    assert_eq!((code, body), (200, json!({ "ok": true })));
    let mut replies = Vec::new();
    for poll in polls {
        replies.push(poll.await.unwrap());
    }
    let cancelled = (200, json!({ "status": { "state": "cancelled" } }));
    assert_eq!(replies.iter().filter(|r| **r == cancelled).count(), 16);
    let refused = replies.iter().find(|r| **r != cancelled).unwrap();
    assert_eq!(
        (refused.0, refused.1["error"]["code"].as_str()),
        (429, Some("too_many_requests"))
    );
    let (code, _) = gw.control("DELETE", &path(&second), None).await;
    assert_eq!(code, 404);
}

#[tokio::test]
async fn files_are_private() {
    let gw = Gateway::start().await;
    gw.pair("owner").await;
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&gw.state_dir), 0o700);
    assert_eq!(mode(&gw.data_dir), 0o700);
    for file in [
        gw.state_dir.join("gateway.json"),
        gw.data_dir.join("identity.json"),
        gw.data_dir.join("devices.json"),
    ] {
        assert_eq!(mode(&file), 0o600, "{}", file.display());
    }
    let state: Value =
        serde_json::from_slice(&std::fs::read(gw.state_dir.join("gateway.json")).unwrap()).unwrap();
    let keys: Vec<&str> = state
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "pid",
            "port",
            "startedAt",
            "version",
            "controlPort",
            "controlToken"
        ]
    );
    assert!(gw.state.control_token.len() >= 43);
    let devices: Value =
        serde_json::from_slice(&std::fs::read(gw.data_dir.join("devices.json")).unwrap()).unwrap();
    assert_eq!(devices["version"], 1);
    let record = &devices["devices"][0];
    assert_eq!(record["tokenHash"].as_str().unwrap().len(), 64);
}
