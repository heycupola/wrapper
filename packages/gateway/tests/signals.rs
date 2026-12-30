//! The public API only, in its own test binary because it signals the whole
//! process: `run` publishes `gateway.json`, answers the control API, and
//! returns cleanly on SIGTERM and SIGINT.

use rustix::process::{Signal, getpid, kill_process};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wrapper_gateway::{GatewayOptions, GatewayState, GatewayStatus, run};

fn options(dir: &Path) -> GatewayOptions {
    GatewayOptions {
        state_dir: dir.join("state"),
        data_dir: dir.join("data"),
        bind: "127.0.0.1:0".parse().unwrap(),
        name: "Signals".into(),
        hosts: Vec::new(),
        tunnel_enabled: false,
        cloudflared: |_| Ok(None),
        push_relay: None,
        idle_timeout: Duration::from_secs(3600),
    }
}

async fn published(path: &Path) -> GatewayState {
    for _ in 0..500 {
        if let Ok(bytes) = std::fs::read(path)
            && let Ok(state) = serde_json::from_slice(&bytes)
        {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("gateway.json never appeared");
}

async fn status(state: &GatewayState) -> GatewayStatus {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", state.control_port))
        .await
        .unwrap();
    let request = format!(
        "GET /v1/status HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        state.control_port, state.control_token
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn run_stops_on_sigterm_and_sigint() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/gateway.json");
    let mut previous = None;
    for signal in [Signal::TERM, Signal::INT] {
        let gateway = tokio::spawn(run(options(dir.path())));
        let state = published(&path).await;
        assert_eq!(state.pid, std::process::id());
        assert_eq!(state.version, env!("CARGO_PKG_VERSION"));
        let status = status(&state).await;
        assert_eq!((status.port, status.name.as_str()), (state.port, "Signals"));
        assert!(status.addresses.is_empty());
        if let Some(id) = previous.replace(status.gateway_id.clone()) {
            assert_eq!(id, status.gateway_id, "the identity is reused");
        }

        kill_process(getpid(), signal).unwrap();
        tokio::time::timeout(Duration::from_secs(10), gateway)
            .await
            .expect("gateway ignored the signal")
            .unwrap()
            .unwrap();
        assert!(!path.exists());
    }
}
