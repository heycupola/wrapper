//! Startup, `gateway.json`, idle exit, stop and restart.

use serde_json::json;
use std::time::{Duration, Instant};

use super::*;

#[tokio::test]
async fn stop_closes_channels_with_1001_and_removes_gateway_json() {
    let gw = Gateway::start().await;
    let (mut device, _, _) = gw.pair("owner").await;
    let state = gw.state_dir.join("gateway.json");
    let (port, token) = (gw.state.control_port, gw.state.control_token.clone());
    let closed = tokio::spawn(async move { device.closed().await });
    gw.stop().await;
    assert_eq!(closed.await.unwrap(), 1001);
    assert!(!state.exists());
    let refused = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    assert!(
        refused.is_err(),
        "control listener still open (token {token})"
    );
}

#[tokio::test]
async fn exits_when_idle() {
    let mut gw = Gateway::start_with(|o, _| o.idle_timeout = Duration::from_millis(200)).await;
    let started = Instant::now();
    gw.finished().await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(!gw.state_dir.join("gateway.json").exists());
}

#[tokio::test]
async fn shared_sessions_pairing_windows_and_devices_keep_it_alive() {
    let mut gw = Gateway::start_with(|o, _| o.idle_timeout = Duration::from_millis(300)).await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (device, _, _) = gw.pair("owner").await;
    gw.set_share("SESSIONAAAAA", false, false);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(
        !gw.task.as_ref().unwrap().is_finished(),
        "a device is connected"
    );
    drop(device);
    gw.open_pairing("owner").await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(
        !gw.task.as_ref().unwrap().is_finished(),
        "a pairing window is open"
    );
    let (_, status) = gw.control("GET", "/v1/status", None).await;
    let window = status["pairing"]["open"].clone();
    assert_eq!(window, true);
    let (_, ticket) = gw.control("POST", "/v1/pairing", None).await;
    let id = ticket["windowId"].as_str().unwrap();
    gw.control("DELETE", &format!("/v1/pairing/{id}"), None)
        .await;
    gw.finished().await.unwrap();
}

#[tokio::test]
async fn one_gateway_per_state_dir_and_identity_survives_restarts() {
    let gw = Gateway::start().await;
    let (_, id, token) = gw.pair("owner").await;
    let before = gw.status().await;

    let mut opts = options(gw.dir.path());
    opts.name = "Other".into();
    let error = crate::daemon::run_with(opts, tuning()).await.unwrap_err();
    assert!(error.to_string().contains("already running"), "{error:#}");
    assert!(gw.state_dir.join("gateway.json").exists());

    let Gateway { dir, task, .. } = gw;
    let state: GatewayState = read_private(&dir.path().join("state/gateway.json"))
        .unwrap()
        .unwrap();
    let (code, _) = http(
        state.control_port,
        "POST",
        "/v1/stop",
        &[
            ("Host", "127.0.0.1"),
            ("Authorization", &format!("Bearer {}", state.control_token)),
        ],
        None,
    )
    .await;
    assert_eq!(code, 200);
    task.unwrap().await.unwrap().unwrap();

    // A stale gateway.json from a crash is replaced.
    std::fs::write(dir.path().join("state/gateway.json"), "{}").unwrap();
    let mut opts = options(dir.path());
    opts.name = "Renamed".into();
    let again = Gateway::launch(dir, opts, tuning()).await;
    let after = again.status().await;
    assert_eq!(after["gatewayId"], before["gatewayId"]);
    assert_eq!(after["publicKey"], before["publicKey"]);
    assert_eq!(after["name"], "Renamed");
    assert_ne!(again.state.control_token, state.control_token);
    let mut device = again.auth(&id, &token).await;
    let ready_again = device.request(json!({ "t": "ping", "id": 1 })).await;
    assert_eq!(ready_again["t"], "pong");
    again.stop().await;
}

#[tokio::test]
async fn a_corrupt_identity_is_refused_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let opts = options(dir.path());
    private_dir(&opts.data_dir);
    let path = opts.data_dir.join("identity.json");
    wrapper_state::write_private(&path, &json!({ "version": 1, "gatewayId": "nope" })).unwrap();
    let before = std::fs::read(&path).unwrap();
    let error = crate::daemon::run_with(opts, tuning()).await.unwrap_err();
    assert!(format!("{error:#}").contains("identity.json"), "{error:#}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!dir.path().join("state/gateway.json").exists());
}

#[tokio::test]
async fn the_public_entry_point_runs_on_a_current_thread_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let mut opts = options(dir.path());
    opts.idle_timeout = Duration::from_millis(100);
    let state = opts.state_dir.join("gateway.json");
    let started = Instant::now();
    crate::run(opts).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(!state.exists());
}
