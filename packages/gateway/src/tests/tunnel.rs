//! Remote access with a fake `cloudflared` script: no network, no account.
//! Reachability is checked with a real Noise handshake against this gateway's
//! local port instead of the quick tunnel hostname.

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use super::*;

const URL: &str = "wss://quick-brown-fox.trycloudflare.com";

const HELPER: &str = r#"#!/bin/sh
echo "$$ $*" >> "$(dirname "$0")/calls"
echo "2026-01-01T00:00:00Z INF Requesting new quick Tunnel on trycloudflare.com..." >&2
echo "2026-01-01T00:00:00Z INF |  https://quick-brown-fox.trycloudflare.com                    |" >&2
echo "2026-01-01T00:00:01Z INF Registered tunnel connection connIndex=0 location=ams01" >&2
exec sleep 30
"#;

const CRASHING: &str = r#"#!/bin/sh
echo "$$ $*" >> "$(dirname "$0")/calls"
echo "failed to request quick Tunnel" >&2
exit 3
"#;

fn missing(_: &std::path::Path) -> anyhow::Result<Option<PathBuf>> {
    Ok(None)
}

fn found(dir: &std::path::Path) -> anyhow::Result<Option<PathBuf>> {
    Ok(Some(dir.join("fake-cloudflared")))
}

fn install(dir: &Path, script: &str) {
    private_dir(dir);
    let path = dir.join("fake-cloudflared");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn local_tuning(t: &mut Tuning) {
    t.tunnel.verify = |_, key, port| {
        Box::pin(crate::tunnel::verify_reachable(
            format!("ws://127.0.0.1:{port}"),
            key,
        ))
    };
    t.tunnel.verify_delay = Duration::ZERO;
    t.tunnel.backoff_initial = Duration::from_millis(50);
    t.tunnel.backoff_max = Duration::from_millis(200);
    t.tunnel.kill_grace = Duration::from_millis(500);
}

fn calls(gw: &Gateway) -> Vec<String> {
    std::fs::read_to_string(gw.data_dir.join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn pid(call: &str) -> u32 {
    call.split(' ').next().unwrap().parse().unwrap()
}

async fn tunnel_until(gw: &Gateway, status: &str) -> Value {
    for _ in 0..500 {
        let (_, body) = gw.control("GET", "/v1/tunnel", None).await;
        if body["tunnel"]["status"] == status {
            return body["tunnel"].clone();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("tunnel never reached {status}");
}

#[tokio::test]
async fn a_missing_helper_is_reported_and_local_use_continues() {
    let gw = Gateway::start_with(|o, _| o.cloudflared = missing).await;
    let (code, body) = gw
        .control("PUT", "/v1/tunnel", Some(json!({ "enabled": true })))
        .await;
    assert_eq!(
        (code, body["error"]["code"].as_str()),
        (409, Some("unavailable"))
    );
    let (_, body) = gw.control("GET", "/v1/tunnel", None).await;
    let tunnel = &body["tunnel"];
    assert_eq!(
        (tunnel["status"].as_str(), tunnel["enabled"].as_bool()),
        (Some("error"), Some(false))
    );
    assert!(tunnel["error"].as_str().unwrap().contains("cloudflared"));
    assert_eq!(gw.status().await["addresses"], json!([HOST]));
    gw.pair("owner").await.0.ping().await;

    let failing = Gateway::start_with(|o, _| {
        o.cloudflared = |_| anyhow::bail!("checksum mismatch");
        o.tunnel_enabled = true;
    })
    .await;
    let tunnel = failing.status().await["tunnel"].clone();
    assert_eq!(tunnel["status"], "error");
    assert!(
        tunnel["error"]
            .as_str()
            .unwrap()
            .contains("checksum mismatch"),
        "{tunnel}"
    );
}

#[tokio::test]
async fn a_verified_tunnel_is_advertised_and_its_helper_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let mut opts = options(dir.path());
    install(&opts.data_dir, HELPER);
    opts.cloudflared = found;
    opts.tunnel_enabled = true;
    let mut t = tuning();
    local_tuning(&mut t);
    let gw = Gateway::launch(dir, opts, t).await;

    let tunnel = tunnel_until(&gw, "running").await;
    assert_eq!(
        tunnel,
        json!({ "status": "running", "url": URL, "error": null, "enabled": true })
    );
    let first = calls(&gw);
    assert_eq!(first.len(), 1);
    let args = first[0].split_once(' ').unwrap().1;
    assert_eq!(
        args,
        format!(
            "tunnel --no-autoupdate --url http://127.0.0.1:{}",
            gw.state.port
        )
    );
    let helper = pid(&first[0]);
    assert!(wrapper_state::alive(helper));
    assert_eq!(gw.status().await["addresses"], json!([HOST, URL]));
    let ticket = gw.open_pairing("owner").await;
    assert_eq!(ticket["addresses"], json!([HOST, URL]));

    // A device that is already connected hears about address changes.
    let (mut device, _, _) = gw.pair("owner").await;
    let (code, body) = gw
        .control("PUT", "/v1/tunnel", Some(json!({ "enabled": false })))
        .await;
    assert_eq!(code, 200);
    assert_eq!(
        body["tunnel"],
        json!({ "status": "off", "url": null, "error": null, "enabled": false })
    );
    let addresses = device.recv_until(|v| v["t"] == "addresses").await;
    assert_eq!(addresses["addresses"], json!([HOST]));
    assert!(
        !wrapper_state::alive(helper),
        "helper still running after disable"
    );

    let (code, body) = gw
        .control("PUT", "/v1/tunnel", Some(json!({ "enabled": true })))
        .await;
    assert_eq!(
        (code, body["tunnel"]["enabled"].as_bool()),
        (200, Some(true))
    );
    tunnel_until(&gw, "running").await;
    let second = pid(&calls(&gw)[1]);
    assert!(wrapper_state::alive(second));
    gw.stop().await;
    assert!(
        !wrapper_state::alive(second),
        "helper still running after stop"
    );
}

#[tokio::test]
async fn an_unverified_url_is_never_advertised() {
    let dir = tempfile::tempdir().unwrap();
    let mut opts = options(dir.path());
    install(&opts.data_dir, HELPER);
    opts.cloudflared = found;
    let mut t = tuning();
    local_tuning(&mut t);
    t.tunnel.verify = |_, _, _| Box::pin(async { anyhow::bail!("NXDOMAIN") });
    let gw = Gateway::launch(dir, opts, t).await;
    let (code, _) = gw
        .control("PUT", "/v1/tunnel", Some(json!({ "enabled": true })))
        .await;
    assert_eq!(code, 200);
    let tunnel = eventually_error(&gw).await;
    assert_eq!(tunnel["status"], "starting");
    assert_eq!(tunnel["url"], Value::Null);
    assert!(
        tunnel["error"].as_str().unwrap().contains("NXDOMAIN"),
        "{tunnel}"
    );
    assert_eq!(gw.status().await["addresses"], json!([HOST]));
    gw.stop().await;
}

async fn eventually_error(gw: &Gateway) -> Value {
    for _ in 0..500 {
        let (_, body) = gw.control("GET", "/v1/tunnel", None).await;
        if body["tunnel"]["error"].is_string() {
            return body["tunnel"].clone();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no tunnel error reported");
}

#[tokio::test]
async fn a_crashing_helper_is_restarted_with_backoff() {
    let dir = tempfile::tempdir().unwrap();
    let mut opts = options(dir.path());
    install(&opts.data_dir, CRASHING);
    opts.cloudflared = found;
    opts.tunnel_enabled = true;
    let mut t = tuning();
    local_tuning(&mut t);
    let gw = Gateway::launch(dir, opts, t).await;
    eventually("restarts", || (calls(&gw).len() >= 3).then_some(())).await;
    let tunnel = eventually_error(&gw).await;
    assert!(
        tunnel["error"].as_str().unwrap().contains("exited"),
        "{tunnel}"
    );
    assert_eq!(tunnel["enabled"], true);
    assert_eq!(gw.status().await["addresses"], json!([HOST]));
    gw.stop().await;
}
