//! `/v1/channel`: pairing, auth, sessions, proxying, revocation and limits.

use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{self as ts, Message};
use wrapper_protocol::Pairing;
use wrapper_state::{Wait, WaitKind};

use super::*;
use crate::util::{b64, random};

fn pair_message(code: &Value) -> Value {
    json!({ "t": "pair", "id": 1, "code": code, "device": { "name": "Phone", "platform": "ios" } })
}

#[tokio::test]
async fn pairing_lifecycle() {
    let gw = Gateway::start().await;
    let status = gw.status().await;
    assert_eq!(status["pairing"], json!({ "open": false }));
    assert_eq!(status["addresses"], json!([HOST]));

    let ticket = gw.open_pairing("owner").await;
    let window = ticket["windowId"].as_str().unwrap().to_owned();
    assert!(window.starts_with("pw_"));
    assert_eq!(ticket["addresses"], json!([HOST]));
    let uri = Pairing::parse(ticket["uri"].as_str().unwrap()).unwrap();
    assert_eq!(uri.public_key, gw.public_key());
    assert_eq!(uri.code, ticket["code"].as_str().unwrap());
    assert_eq!(uri.name, "Test Gateway");
    assert_eq!(gw.status().await["pairing"]["open"], true);

    let path = format!("/v1/pairing/{window}?wait=5000");
    let poll = {
        let (port, token) = (gw.state.control_port, gw.state.control_token.clone());
        tokio::spawn(async move {
            let auth = format!("Bearer {token}");
            let host = format!("127.0.0.1:{port}");
            http(
                port,
                "GET",
                &path,
                &[("Host", &host), ("Authorization", &auth)],
                None,
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut device = Device::connect(&gw).await;
    let paired = device.request(pair_message(&ticket["formattedCode"])).await;
    assert_eq!(paired["t"], "paired");
    assert_eq!(paired["id"], 1);
    assert_eq!(paired["role"], "owner");
    assert_eq!(paired["addresses"], json!([HOST]));
    assert_eq!(paired["gateway"]["id"], status["gatewayId"]);
    assert_eq!(paired["gateway"]["protocol"], 1);
    let id = paired["deviceId"].as_str().unwrap().to_owned();
    let token = paired["token"].as_str().unwrap().to_owned();
    assert!(wrapper_protocol::parse_control(&paired).is_some());

    let (code, body) = poll.await.unwrap();
    assert_eq!(code, 200);
    assert_eq!(
        body,
        json!({ "status": { "state": "paired", "deviceId": id } })
    );

    // One use only.
    let mut again = Device::connect(&gw).await;
    again
        .refused(pair_message(&ticket["code"]), "invalid_code", 4003)
        .await;

    // The pairing channel stays open as an authenticated channel.
    device.ping().await;
    let status = gw.status().await;
    assert_eq!(status["pairing"], json!({ "open": false }));
    assert_eq!(status["devices"][0]["id"], id.as_str());
    assert_eq!(status["devices"][0]["channels"], 1);

    let mut second = gw.auth(&id, &token).await;
    second.ping().await;
    let (_, devices) = gw.control("GET", "/v1/devices", None).await;
    let listed = &devices["devices"][0];
    assert_eq!(listed["channels"], 2);
    assert_eq!(listed["name"], "Phone");
    assert_eq!(listed["platform"], "ios");
    assert_eq!(listed["role"], "owner");
    assert!(!devices.to_string().contains(&token));
    assert!(!devices.to_string().contains("tokenHash"));
    let stored = std::fs::read_to_string(gw.data_dir.join("devices.json")).unwrap();
    assert!(!stored.contains(&token), "only the token hash is stored");
}

#[tokio::test]
async fn wrong_codes_invalidate_the_window_then_attempts_are_rate_limited() {
    let gw = Gateway::start().await;
    let ticket = gw.open_pairing("owner").await;
    let window = ticket["windowId"].as_str().unwrap();
    for _ in 0..5 {
        let mut device = Device::connect(&gw).await;
        device
            .refused(pair_message(&json!("AAAAAAAA")), "invalid_code", 4003)
            .await;
    }
    let (_, status) = gw
        .control("GET", &format!("/v1/pairing/{window}"), None)
        .await;
    assert_eq!(status, json!({ "status": { "state": "invalidated" } }));
    let mut device = Device::connect(&gw).await;
    let error = device.request(pair_message(&ticket["code"])).await;
    assert_ne!(error["t"], "paired", "an invalidated window must not pair");
    assert_eq!(device.closed().await, 4003);

    // 10 attempts per minute across all windows.
    gw.open_pairing("owner").await;
    for _ in 6..10 {
        let mut device = Device::connect(&gw).await;
        device
            .refused(pair_message(&json!("AAAAAAAA")), "invalid_code", 4003)
            .await;
    }
    let mut device = Device::connect(&gw).await;
    device
        .refused(pair_message(&json!("AAAAAAAA")), "rate_limited", 4008)
        .await;
}

#[tokio::test]
async fn pairing_windows_expire() {
    let gw = Gateway::start_with(|_, t| t.pairing_ttl = Duration::from_millis(300)).await;
    let ticket = gw.open_pairing("viewer").await;
    let window = ticket["windowId"].as_str().unwrap();
    let started = std::time::Instant::now();
    let (code, body) = gw
        .control("GET", &format!("/v1/pairing/{window}?wait=5000"), None)
        .await;
    assert_eq!(
        (code, body),
        (200, json!({ "status": { "state": "expired" } }))
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    let mut device = Device::connect(&gw).await;
    device
        .refused(pair_message(&ticket["code"]), "expired_code", 4003)
        .await;
}

#[tokio::test]
async fn auth_failures_and_their_rate_limit() {
    let gw = Gateway::start().await;
    let (_, id, token) = gw.pair("owner").await;
    let wrong = b64(&random::<32>());
    let mut device = Device::connect(&gw).await;
    device
        .refused(
            json!({ "t": "auth", "deviceId": id, "token": wrong }),
            "unknown_device",
            4003,
        )
        .await;
    let mut device = Device::connect(&gw).await;
    device
        .refused(
            json!({ "t": "auth", "deviceId": "dev_AAAAAAAAAAAA", "token": token }),
            "unknown_device",
            4003,
        )
        .await;
    // Malformed: not even a valid control message.
    let mut device = Device::connect(&gw).await;
    device
        .refused(json!({ "t": "auth", "deviceId": id }), "bad_request", 4003)
        .await;
    // Anything but pair or auth first.
    let mut device = Device::connect(&gw).await;
    device
        .refused(json!({ "t": "sessions.list" }), "bad_request", 4003)
        .await;

    for _ in 2..10 {
        let mut device = Device::connect(&gw).await;
        device
            .refused(
                json!({ "t": "auth", "deviceId": id, "token": wrong }),
                "unknown_device",
                4003,
            )
            .await;
    }
    let mut device = Device::connect(&gw).await;
    device
        .refused(
            json!({ "t": "auth", "deviceId": id, "token": wrong }),
            "rate_limited",
            4008,
        )
        .await;
    // A valid credential still works while limited.
    gw.auth(&id, &token).await.ping().await;
}

#[tokio::test]
async fn owner_session_proxy() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    let hidden = FakeHost::start("SESSIONBBBBB").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    gw.share(&hidden, "SESSIONBBBBB", false, false);
    let (mut device, id, _) = gw.pair("owner").await;

    let list = eventually_sessions(&mut device, 1).await;
    assert_eq!(
        list["sessions"],
        json!([{
            "id": "SESSIONAAAAA",
            "title": "zsh",
            "shell": "/bin/zsh -l",
            "cwd": "/home/me/project",
            "createdAt": "2026-01-01T00:00:00.000Z",
            "access": "rw",
        }])
    );
    device
        .refused_soft(
            json!({ "t": "session.open", "id": 2, "sessionId": "SESSIONBBBBB" }),
            "not_found",
        )
        .await;

    let (ready, caps) = device.open("SESSIONAAAAA").await;
    assert_eq!(
        ready,
        json!({ "t": "session.ready", "id": 5, "sessionId": "SESSIONAAAAA", "access": "rw" })
    );
    assert_eq!(
        caps,
        json!({ "protocolVersion": 1, "type": "viewer.caps", "sessionId": "SESSIONAAAAA", "peerId": id, "canInput": true, "isOwner": true })
    );
    assert_eq!(device.recv().await["type"], "session.opened");
    assert_eq!(device.recv().await["data"], "$ ");
    assert_eq!(gw.status().await["sessions"][0]["channels"], 1);

    // Device frames are rebuilt: no `from`, unknown fields dropped.
    device
        .send(json!({ "type": "input", "sessionId": "SESSIONAAAAA", "data": "ls\r", "from": "spoof", "extra": 1 }))
        .await;
    let echo = device.recv().await;
    assert_eq!(echo["type"], "output");
    assert_eq!(echo["data"], "ls\r");
    // Wrong session, unknown and invalid frames are dropped.
    device
        .send(json!({ "type": "input", "sessionId": "SESSIONBBBBB", "data": "x" }))
        .await;
    device
        .send(json!({ "type": "attach", "sessionId": "SESSIONAAAAA" }))
        .await;
    device
        .send(json!({ "type": "resize", "sessionId": "SESSIONAAAAA", "size": { "cols": 0, "rows": 5 } }))
        .await;
    device
        .send(json!({ "type": "resize", "sessionId": "SESSIONAAAAA", "size": { "cols": 100, "rows": 30, "x": 1 } }))
        .await;
    device
        .send(json!({ "type": "detach", "sessionId": "SESSIONAAAAA" }))
        .await;
    let frames = host.wait_frames(3).await;
    assert_eq!(
        frames,
        vec![
            json!({ "protocolVersion": 1, "type": "input", "sessionId": "SESSIONAAAAA", "data": "ls\r" }),
            json!({ "protocolVersion": 1, "type": "resize", "sessionId": "SESSIONAAAAA", "size": { "cols": 100, "rows": 30 } }),
            json!({ "protocolVersion": 1, "type": "detach", "sessionId": "SESSIONAAAAA" }),
        ]
    );
    // Control messages other than ping are refused on a session channel.
    device
        .refused_soft(json!({ "t": "sessions.list", "id": 3 }), "bad_request")
        .await;
    device.ping().await;

    // Host frames that are not for devices, or invalid, are not forwarded.
    host.send(json!({ "type": "viewer.caps", "sessionId": "SESSIONAAAAA", "peerId": "x", "canInput": true }));
    host.send(json!({ "type": "output", "sessionId": "SESSIONAAAAA" }));
    // Oversized output is split on character boundaries.
    let data = format!("{}{}", "\u{0}".repeat(30_000), "é".repeat(35_536));
    host.send(json!({ "protocolVersion": 1, "type": "output", "sessionId": "SESSIONAAAAA", "data": data }));
    let mut joined = String::new();
    let mut parts = 0;
    while joined.len() < data.len() {
        let part = device.recv().await;
        assert_eq!(part["type"], "output", "{part}");
        joined.push_str(part["data"].as_str().unwrap());
        parts += 1;
    }
    assert_eq!(joined, data);
    assert!(parts > 1);

    host.send(json!({ "protocolVersion": 1, "type": "session.closed", "sessionId": "SESSIONAAAAA", "exitCode": 0 }));
    assert_eq!(device.recv().await["type"], "session.closed");
    host.close();
    assert_eq!(device.closed().await, 4001);
}

impl Device {
    /// An `error` reply that leaves the channel open.
    async fn refused_soft(&mut self, value: Value, code: &str) {
        let error = self.control(value).await;
        assert_eq!(
            (error["t"].as_str(), error["code"].as_str()),
            (Some("error"), Some(code)),
            "{error}"
        );
        self.ping().await;
    }
}

#[tokio::test]
async fn synchronized_screens_pass_when_device_and_host_know_them() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, id, token) = gw.pair("viewer").await;
    eventually_sessions(&mut device, 1).await;
    let screen = json!({ "seq": 7, "size": { "cols": 52, "rows": 34 } });
    let open =
        json!({ "t": "session.open", "id": 5, "sessionId": "SESSIONAAAAA", "screen": screen });

    // A host from before the update sends its raw stream.
    let ready = device.request(open.clone()).await;
    assert_eq!(ready["t"], "session.ready", "{ready}");
    assert!(ready.get("screen").is_none());
    device.recv_until(|v| v["type"] == "output").await;

    // A device from before the update is not told about screens.
    *host.screens.lock().unwrap() = true;
    let mut old = gw.auth(&id, &token).await;
    let (ready, _) = old.open("SESSIONAAAAA").await;
    assert!(ready.get("screen").is_none());

    let mut device = gw.auth(&id, &token).await;
    let ready = device.request(open).await;
    assert_eq!(ready["screen"], true);
    assert_eq!(
        *host.queries.lock().unwrap(),
        ["&screen=7&cols=52&rows=34", "", "&screen=7&cols=52&rows=34"]
    );
    let sent = json!({
        "protocolVersion": 1, "type": "screen", "sessionId": "SESSIONAAAAA", "seq": 8, "base": 7,
        "size": { "cols": 52, "rows": 34 }, "top": 3, "scrolled": 1, "first": 0, "echo": true,
        "input": 0, "data": "\u{1b}[H$ ", "last": true
    });
    host.send(sent.clone());
    assert_eq!(device.recv_until(|v| v["type"] == "screen").await, sent);
    let lines = json!({
        "protocolVersion": 1, "type": "screen.lines", "sessionId": "SESSIONAAAAA",
        "from": 0, "count": 1, "data": "old", "last": true
    });
    host.send(lines.clone());
    assert_eq!(device.recv().await, lines);

    // Watching needs confirmations and scrollback, but no typing.
    let session = "SESSIONAAAAA";
    let received = host.frames().len();
    for frame in [
        json!({ "type": "input", "sessionId": session, "data": "x", "n": 1 }),
        json!({ "type": "screen.ack", "sessionId": session, "seq": 8, "more": 1 }),
        json!({ "type": "screen.history", "sessionId": session, "before": 3, "count": 2 }),
    ] {
        device.send(frame).await;
    }
    let frames = host.wait_frames(received + 2).await;
    assert_eq!(
        frames[received..],
        [
            json!({ "protocolVersion": 1, "type": "screen.ack", "sessionId": session, "seq": 8 }),
            json!({ "protocolVersion": 1, "type": "screen.history", "sessionId": session, "before": 3, "count": 2 }),
        ]
    );
    gw.set_share(session, true, true);
    device.recv_until(|v| v["canInput"] == true).await;
    device
        .send(json!({ "type": "input", "sessionId": session, "data": "x", "n": 2 }))
        .await;
    let frames = host.wait_frames(received + 3).await;
    assert_eq!(frames[received + 2]["n"], 2);
}

#[tokio::test]
async fn watchers_learn_that_a_session_waits() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, _, _) = gw.pair("viewer").await;
    eventually_sessions(&mut device, 1).await;
    let list = device
        .request(json!({ "t": "sessions.watch", "id": 8 }))
        .await;
    assert!(list["sessions"][0].get("waiting").is_none());
    wrapper_state::set_waiting(&gw.state_dir, "SESSIONAAAAA", true).unwrap();
    assert_eq!(device.recv().await["sessions"][0]["waiting"], true);
    wrapper_state::set_waiting(&gw.state_dir, "SESSIONAAAAA", false).unwrap();
    assert!(device.recv().await["sessions"][0].get("waiting").is_none());
}

/// As the host writes it when a program asks something.
fn asks(since: &str, id: &str) -> Option<Wait> {
    Some(Wait {
        since: since.into(),
        kind: Some(WaitKind::Permission),
        agent: Some("Claude Code".into()),
        question: Some(id.into()),
    })
}

const SINCE: &str = "2027-01-02T09:00:00Z";

#[tokio::test]
async fn a_list_says_what_is_asked() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut owner, _, _) = gw.pair("owner").await;
    let (mut viewer, _, _) = gw.pair("viewer").await;
    eventually_sessions(&mut owner, 1).await;
    for device in [&mut owner, &mut viewer] {
        device
            .request(json!({ "t": "sessions.watch", "id": 8 }))
            .await;
    }
    let question = json!({
        "id": "QUESTIONAAAA", "text": "Run the tests\nDo you want to proceed?", "command": "npm test",
        "complete": true, "choices": [{ "label": "Yes", "role": "allow" }, { "label": "No", "role": "deny" }],
    });
    *host.question.lock().unwrap() = Some(question.clone());
    let set = |wait| wrapper_state::set_wait(&gw.state_dir, "SESSIONAAAAA", wait).unwrap();
    set(asks(SINCE, "QUESTIONAAAA"));
    let wait = json!({ "since": SINCE, "kind": "permission", "agent": "Claude Code" });
    // Not before the question is known.
    let entry = owner.recv().await["sessions"][0].clone();
    assert_eq!(entry["waiting"], true);
    let mut full = wait.clone();
    full["question"] = question.clone();
    assert_eq!(entry["wait"], full);
    // Who only watches gets no id to answer with.
    let entry = viewer.recv().await["sessions"][0].clone();
    let mut seen = question.clone();
    seen.as_object_mut().unwrap().remove("id");
    seen.as_object_mut().unwrap().remove("choices");
    assert_eq!(entry["access"], "view");
    assert_eq!(entry["wait"]["question"], seen);
    assert_eq!(*host.queries.lock().unwrap(), ["&question=1"]);

    set(None);
    for device in [&mut owner, &mut viewer] {
        let entry = device.recv().await["sessions"][0].clone();
        assert!(entry.get("waiting").is_none() && entry.get("wait").is_none());
    }

    // The host already asks something else, so this id is no one's.
    set(asks(SINCE, "QUESTIONBBBB"));
    assert_eq!(owner.recv().await["sessions"][0]["wait"], wait);
    // One that does not answer holds the list up for a moment only.
    *host.question.lock().unwrap() = None;
    set(None);
    owner.recv().await;
    set(asks(SINCE, "QUESTIONCCCC"));
    assert_eq!(owner.recv().await["sessions"][0]["wait"], wait);
}

/// `sessions.list` until it has `count` entries (the registry is polled).
async fn eventually_sessions(device: &mut Device, count: usize) -> Value {
    for _ in 0..200 {
        let list = device
            .request(json!({ "t": "sessions.list", "id": 7 }))
            .await;
        if list["sessions"]
            .as_array()
            .is_some_and(|s| s.len() == count)
        {
            return list;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("sessions never reached {count}");
}

#[tokio::test]
async fn viewers_type_only_with_guest_input() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, _, _) = gw.pair("viewer").await;
    let list = eventually_sessions(&mut device, 1).await;
    assert_eq!(list["sessions"][0]["access"], "view");
    let (ready, caps) = device.open("SESSIONAAAAA").await;
    assert_eq!(ready["access"], "view");
    assert_eq!(
        (caps["canInput"].as_bool(), caps["isOwner"].as_bool()),
        (Some(false), Some(false))
    );
    device.recv_until(|v| v["data"] == "$ ").await;

    device
        .send(json!({ "type": "input", "sessionId": "SESSIONAAAAA", "data": "rm -rf /\r" }))
        .await;
    device
        .send(json!({ "type": "resize", "sessionId": "SESSIONAAAAA", "size": { "cols": 90, "rows": 20 } }))
        .await;
    let frames = host.wait_frames(1).await;
    assert_eq!(frames[0]["type"], "resize");

    gw.set_share("SESSIONAAAAA", true, true);
    let caps = device.recv_until(|v| v["type"] == "viewer.caps").await;
    assert_eq!(caps["canInput"], true);
    device
        .send(json!({ "type": "input", "sessionId": "SESSIONAAAAA", "data": "ok\r" }))
        .await;
    assert_eq!(
        device.recv_until(|v| v["type"] == "output").await["data"],
        "ok\r"
    );

    gw.set_share("SESSIONAAAAA", true, false);
    let caps = device.recv_until(|v| v["type"] == "viewer.caps").await;
    assert_eq!(caps["canInput"], false);
    device
        .send(json!({ "type": "input", "sessionId": "SESSIONAAAAA", "data": "no\r" }))
        .await;
    device.ping().await;
    let inputs: Vec<_> = host
        .frames()
        .into_iter()
        .filter(|f| f["type"] == "input")
        .map(|f| f["data"].clone())
        .collect();
    assert_eq!(inputs, vec![json!("ok\r")]);
}

#[tokio::test]
async fn registry_changes_reach_watchers_and_attached_channels() {
    let gw = Gateway::start().await;
    let a = FakeHost::start("SESSIONAAAAA").await;
    let b = FakeHost::start("SESSIONBBBBB").await;
    gw.share(&a, "SESSIONAAAAA", true, false);
    let (mut watcher, id, token) = gw.pair("owner").await;
    eventually_sessions(&mut watcher, 1).await;
    let list = watcher
        .request(json!({ "t": "sessions.watch", "id": 8 }))
        .await;
    assert_eq!(list["id"], 8);

    gw.share(&b, "SESSIONBBBBB", true, false);
    let pushed = watcher.recv().await;
    assert_eq!(pushed["t"], "sessions");
    assert!(pushed.get("id").is_none());
    assert_eq!(pushed["sessions"].as_array().unwrap().len(), 2);

    let mut viewer_a = gw.auth(&id, &token).await;
    viewer_a.open("SESSIONAAAAA").await;
    let mut viewer_b = gw.auth(&id, &token).await;
    viewer_b.open("SESSIONBBBBB").await;

    gw.set_share("SESSIONAAAAA", false, false);
    assert_eq!(viewer_a.closed().await, 4011);
    let pushed = watcher.recv().await;
    assert_eq!(pushed["sessions"][0]["id"], "SESSIONBBBBB");

    wrapper_state::unregister(&gw.state_dir, "SESSIONBBBBB").unwrap();
    assert_eq!(viewer_b.closed().await, 4001);
    assert_eq!(watcher.recv().await["sessions"], json!([]));

    let unwatch = json!({ "t": "sessions.unwatch" });
    watcher.send(unwatch).await;
    watcher.ping().await;
    gw.share(&b, "SESSIONCCCCCC", true, false);
    tokio::time::sleep(Duration::from_millis(300)).await;
    watcher.ping().await;
}

#[tokio::test]
async fn unreachable_or_refusing_hosts_leave_the_channel_usable() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    let mut wrong = FakeHost::start("SESSIONBBBBB").await;
    wrong.token = "not-the-token".into();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = closed.local_addr().unwrap().port();
    drop(closed);
    gw.share(&host, "SESSIONAAAAA", true, false);
    gw.share(&wrong, "SESSIONBBBBB", true, false);
    wrapper_state::register(
        &gw.state_dir,
        SessionRecord {
            id: "SESSIONDEAD0".into(),
            pid: std::process::id(),
            port: dead_port,
            cwd: "/".into(),
            shell: "sh".into(),
            label: Some("dead".into()),
            created_at: "2026-01-01T00:00:00.000Z".into(),
            shared: true,
            guest_input: false,
            waiting: false,
            wait: None,
            local_token: "x".into(),
        },
    )
    .unwrap();
    let (mut device, _, _) = gw.pair("owner").await;
    eventually_sessions(&mut device, 3).await;
    for session in ["SESSIONDEAD0", "SESSIONBBBBB"] {
        let error = device
            .request(json!({ "t": "session.open", "id": 4, "sessionId": session }))
            .await;
        assert_eq!(
            error,
            json!({ "t": "error", "id": 4, "code": "not_found", "message": "Session is not reachable." })
        );
    }
    assert_eq!(*wrong.rejected.lock().unwrap(), 1);
    device.open("SESSIONAAAAA").await;
    // At most one session per channel.
    device
        .refused_soft(
            json!({ "t": "session.open", "id": 6, "sessionId": "SESSIONAAAAA" }),
            "bad_request",
        )
        .await;
}

#[tokio::test]
async fn revocation_closes_channels_and_rename_persists() {
    let gw = Gateway::start().await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut paired, id, token) = gw.pair("owner").await;
    let (_, other, _) = gw.pair("viewer").await;
    let mut attached = gw.auth(&id, &token).await;
    eventually_sessions(&mut attached, 1).await;
    attached.open("SESSIONAAAAA").await;

    let (code, body) = gw
        .control(
            "PATCH",
            &format!("/v1/devices/{other}"),
            Some(json!({ "name": "Tablet" })),
        )
        .await;
    assert_eq!((code, body), (200, json!({ "ok": true })));
    let (code, _) = gw
        .control(
            "PATCH",
            &format!("/v1/devices/{other}"),
            Some(json!({ "name": "" })),
        )
        .await;
    assert_eq!(code, 400);

    let (code, body) = gw
        .control("DELETE", &format!("/v1/devices/{id}"), None)
        .await;
    assert_eq!((code, body), (200, json!({ "ok": true })));
    assert_eq!(paired.closed().await, 4012);
    assert_eq!(attached.closed().await, 4012);
    let mut again = Device::connect(&gw).await;
    again
        .refused(
            json!({ "t": "auth", "deviceId": id, "token": token }),
            "revoked",
            4003,
        )
        .await;
    let (code, body) = gw
        .control("DELETE", &format!("/v1/devices/{id}"), None)
        .await;
    assert_eq!(code, 404);
    assert_eq!(body["error"]["code"], "not_found");

    let (_, devices) = gw.control("GET", "/v1/devices", None).await;
    assert_eq!(devices["devices"].as_array().unwrap().len(), 1);
    assert_eq!(devices["devices"][0]["name"], "Tablet");
    let stored = std::fs::read_to_string(gw.data_dir.join("devices.json")).unwrap();
    assert!(stored.contains("Tablet") && !stored.contains(&id));
}

#[tokio::test]
async fn protocol_violations_and_timeouts() {
    let gw = Gateway::start_with(|_, t| {
        t.handshake_timeout = Duration::from_millis(200);
        t.opening_timeout = Duration::from_millis(200);
    })
    .await;

    // No handshake message.
    let (mut ws, _) = tokio_tungstenite::connect_async(gw.url()).await.unwrap();
    assert_eq!(close_code(&mut ws).await, 4002);
    // Handshake but neither pair nor auth.
    let mut device = Device::connect(&gw).await;
    assert_eq!(device.closed().await, 4008);
    // Both `t` and `type`, or a non-string `t`.
    for bad in [
        json!({ "t": "ping", "type": "input" }),
        json!({ "t": 1 }),
        json!({}),
    ] {
        let (mut device, _, _) = gw.pair("owner").await;
        device.send(bad).await;
        assert_eq!(device.closed().await, 4002);
    }
    // A text frame after the handshake.
    let (mut device, _, _) = gw.pair("owner").await;
    device.raw(Message::Text("{}".into())).await;
    assert_eq!(device.closed().await, 4002);
    // A logical message over 131072 bytes: four full fragments without the
    // final flag (the flag byte is not authenticated), then one more.
    let (mut device, _, _) = gw.pair("owner").await;
    let filler = "x".repeat(wrapper_protocol::MAX_MESSAGE - 34);
    let big = json!({ "t": "ping", "id": 1, "pad": filler });
    let mut fragments = device.transport.encode(&big).unwrap();
    assert_eq!(fragments.len(), 4);
    fragments.last_mut().unwrap()[0] = 0;
    fragments.extend(device.transport.encode(&json!({ "t": "ping" })).unwrap());
    for fragment in fragments {
        device.raw(Message::Binary(fragment.into())).await;
    }
    assert_eq!(device.closed().await, 4002);
    // A WebSocket message larger than one fragment.
    let (mut device, _, _) = gw.pair("owner").await;
    device.raw(Message::Binary(vec![1u8; 40_000].into())).await;
    assert_eq!(device.closed().await, 4002);
    // Invalid control messages from an authenticated device are answered,
    // not fatal; ids are echoed only when valid.
    let (mut device, _, _) = gw.pair("owner").await;
    let error = device.request(json!({ "t": "ready", "id": 4 })).await;
    assert_eq!(
        (error["code"].as_str(), error["id"].as_u64()),
        (Some("bad_request"), Some(4))
    );
    let error = device
        .request(json!({ "t": "sessions.list", "id": "1" }))
        .await;
    assert_eq!(error["code"], "bad_request");
    assert!(error.get("id").is_none());
    device.ping().await;
}

async fn close_code(ws: &mut Socket) -> u16 {
    loop {
        match tokio::time::timeout(WAIT, ws.next()).await.unwrap() {
            Some(Ok(Message::Close(frame))) => return frame.map_or(1005, |f| f.code.into()),
            Some(Ok(_)) => {}
            _ => return 1006,
        }
    }
}

#[tokio::test]
async fn pending_channels_are_capped() {
    let gw = Gateway::start_with(|_, t| t.max_pending = 2).await;
    let (mut a, _) = tokio_tungstenite::connect_async(gw.url()).await.unwrap();
    let (_b, _) = tokio_tungstenite::connect_async(gw.url()).await.unwrap();
    match tokio_tungstenite::connect_async(gw.url()).await {
        Err(ts::Error::Http(response)) => assert_eq!(response.status(), 503),
        other => panic!("expected 503, got {other:?}"),
    }
    a.close(None).await.unwrap();
    while a.next().await.is_some() {}
    let mut device = eventually_device(&gw).await;
    device
        .refused(json!({ "t": "sessions.list" }), "bad_request", 4003)
        .await;
}

async fn eventually_device(gw: &Gateway) -> Device {
    for _ in 0..100 {
        if let Ok(device) = Device::connect_to(&gw.url(), &gw.public_key()).await {
            return device;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the slot was never released");
}

#[tokio::test]
async fn public_listener_serves_only_the_channel() {
    let gw = Gateway::start().await;
    let port = gw.state.port;
    let (code, body) = http(port, "GET", "/healthz", &[("Host", "x")], None).await;
    assert_eq!(
        (code, body),
        (200, json!({ "ok": true, "service": "wrapper-gateway" }))
    );
    for (method, path) in [
        ("GET", "/"),
        ("GET", "/v1/status"),
        ("POST", "/v1/channel"),
        ("GET", "/v1/channel/x"),
    ] {
        let (code, _) = http(port, method, path, &[("Host", "x")], None).await;
        assert_eq!(code, 404, "{method} {path}");
    }
    let (code, _) = http(port, "GET", "/v1/channel", &[("Host", "x")], None).await;
    assert_eq!(code, 426);
}

#[tokio::test]
async fn a_device_that_does_not_read_is_dropped_not_buffered() {
    let gw = Gateway::start_with(|_, t| t.device_buffer = 256 << 10).await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, _, _) = gw.pair("owner").await;
    eventually_sessions(&mut device, 1).await;
    device.open("SESSIONAAAAA").await;
    let chunk = "x".repeat(60_000);
    for _ in 0..400 {
        host.send(json!({ "protocolVersion": 1, "type": "output", "sessionId": "SESSIONAAAAA", "data": chunk }));
        tokio::task::yield_now().await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(device.closed().await, 4008);
    // The gateway itself is fine.
    gw.pair("owner").await.0.ping().await;
}

#[tokio::test]
async fn idle_channels_are_pinged_then_closed() {
    let gw = Gateway::start_with(|_, t| {
        t.ping_after = Duration::from_millis(100);
        t.dead_after = Duration::from_millis(300);
    })
    .await;
    let (device, _, _) = gw.pair("owner").await;
    // A client that answers pings (tungstenite does on read) stays open.
    let Device { mut ws, .. } = device;
    let alive = tokio::time::timeout(Duration::from_millis(700), async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Close(frame))) => return frame.map(|f| u16::from(f.code)),
                Some(Ok(_)) => {}
                _ => return None,
            }
        }
    })
    .await;
    assert!(alive.is_err(), "closed while answering pings: {alive:?}");

    // A silent one is closed with 4008. Reading stops, so pongs stop too.
    let (silent, _, _) = gw.pair("owner").await;
    let Device { mut ws, .. } = silent;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(close_code(&mut ws).await, 4008);
}
