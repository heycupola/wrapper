//! Section 4.5: `push.set`, and what reaches the relay when a session waits.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use wrapper_protocol::open_push;

use super::*;
use crate::util::b64;

type Seen = Arc<Mutex<Vec<Value>>>;

struct Relay {
    url: String,
    seen: Seen,
    answer: Arc<AtomicU16>,
}

impl Relay {
    async fn start() -> Relay {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(AtomicU16::new(204));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://127.0.0.1:{}/api/push",
            listener.local_addr().unwrap().port()
        );
        let app = Router::new()
            .route(
                "/api/push",
                post(
                    |State((seen, answer)): State<(Seen, Arc<AtomicU16>)>,
                     Json(body): Json<Value>| async move {
                        seen.lock().unwrap().push(body);
                        StatusCode::from_u16(answer.load(Ordering::Relaxed)).unwrap()
                    },
                ),
            )
            .with_state((seen.clone(), answer.clone()));
        tokio::spawn(async move { axum::serve(listener, app).await });
        Relay { url, seen, answer }
    }

    async fn received(&self, count: usize) -> Vec<Value> {
        eventually("a notification", || {
            let seen = self.seen.lock().unwrap();
            (seen.len() >= count).then(|| seen.clone())
        })
        .await
    }

    /// Long enough for a registry change to reach the relay if it were going to.
    async fn quiet(&self, count: usize) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(self.seen.lock().unwrap().len(), count);
    }
}

fn target(key: &[u8; 32]) -> Value {
    json!({ "service": "apns", "token": "a1b2c3", "key": b64(key), "sandbox": true })
}

async fn offline(gw: &Gateway) {
    for _ in 0..500 {
        if gw.status().await["devices"] == json!([]) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the device is still connected");
}

fn wait(gw: &Gateway, id: &str, waiting: bool) {
    wrapper_state::set_waiting(&gw.state_dir, id, waiting).unwrap();
}

#[tokio::test]
async fn a_waiting_session_notifies_devices_that_are_away() {
    let relay = Relay::start().await;
    let gw = Gateway::start_with(|opts, _| opts.push_relay = Some(relay.url.clone())).await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let key = [7u8; 32];

    let (mut device, id, token) = gw.pair("owner").await;
    let ok = device
        .request(json!({ "t": "push.set", "id": 5, "push": target(&key) }))
        .await;
    assert_eq!(ok, json!({ "t": "push.ok", "id": 5 }));
    let (_, devices) = gw.control("GET", "/v1/devices", None).await;
    assert_eq!(devices["devices"][0]["push"], true);
    let stored: Value = wrapper_state::read_private(&gw.data_dir.join("devices.json"))
        .unwrap()
        .unwrap();
    assert_eq!(stored["devices"][0]["push"], target(&key));

    // A device that is looking needs no notification.
    device
        .request(json!({ "t": "sessions.watch", "id": 6 }))
        .await;
    wait(&gw, "SESSIONAAAAA", true);
    assert_eq!(device.recv().await["sessions"][0]["waiting"], true);
    relay.quiet(0).await;
    wait(&gw, "SESSIONAAAAA", false);
    device.recv().await;
    drop(device);
    offline(&gw).await;

    wait(&gw, "SESSIONAAAAA", true);
    let seen = relay.received(1).await;
    let body = &seen[0];
    assert_eq!(body["v"], 1);
    assert_eq!(body["service"], "apns");
    assert_eq!(body["token"], "a1b2c3");
    assert_eq!(body["sandbox"], true);
    assert_eq!(body.as_object().unwrap().len(), 5);
    let sealed = b64_decode(body["data"].as_str().unwrap());
    let text: Value = serde_json::from_slice(&open_push(&key, &sealed).unwrap()).unwrap();
    let status = gw.status().await;
    assert_eq!(
        text,
        json!({
            "v": 1,
            "state": "waiting",
            "gateway": { "id": status["gatewayId"], "name": "Test Gateway" },
            "session": { "id": "SESSIONAAAAA", "title": "zsh" },
        })
    );
    assert!(open_push(&[8u8; 32], &sealed).is_none());
    // Still waiting: nothing more, also after a full registry reload.
    tokio::time::sleep(Duration::from_millis(700)).await;
    relay.quiet(1).await;

    // The service no longer knows the token: the gateway forgets it.
    wait(&gw, "SESSIONAAAAA", false);
    relay.answer.store(410, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(100)).await;
    wait(&gw, "SESSIONAAAAA", true);
    relay.received(2).await;
    eventually("the token to go", || {
        let stored: Value =
            wrapper_state::read_private(&gw.data_dir.join("devices.json")).ok()??;
        stored["devices"][0].get("push").is_none().then_some(())
    })
    .await;

    // The device asks again, then turns it off.
    relay.answer.store(204, Ordering::Relaxed);
    let mut device = gw.auth(&id, &token).await;
    device
        .request(json!({ "t": "push.set", "push": target(&key) }))
        .await;
    let ok = device.request(json!({ "t": "push.set", "id": 9 })).await;
    assert_eq!(ok, json!({ "t": "push.ok", "id": 9 }));
    drop(device);
    offline(&gw).await;
    wait(&gw, "SESSIONAAAAA", false);
    tokio::time::sleep(Duration::from_millis(100)).await;
    wait(&gw, "SESSIONAAAAA", true);
    relay.quiet(2).await;
    gw.stop().await;
}

#[tokio::test]
async fn notifications_are_limited_and_can_be_off() {
    let relay = Relay::start().await;
    let gw = Gateway::start_with(|opts, tuning| {
        opts.push_relay = Some(relay.url.clone());
        tuning.pushes_per_minute = 2;
    })
    .await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, _, _) = gw.pair("viewer").await;
    device
        .request(json!({ "t": "push.set", "push": target(&[1u8; 32]) }))
        .await;
    drop(device);
    offline(&gw).await;
    for _ in 0..4 {
        wait(&gw, "SESSIONAAAAA", true);
        tokio::time::sleep(Duration::from_millis(100)).await;
        wait(&gw, "SESSIONAAAAA", false);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    relay.quiet(2).await;
    gw.stop().await;

    let gw = Gateway::start().await;
    let (mut device, _, _) = gw.pair("owner").await;
    let refused = device
        .request(json!({ "t": "push.set", "id": 2, "push": target(&[1u8; 32]) }))
        .await;
    assert_eq!(refused["t"], "error");
    assert_eq!(refused["code"], "forbidden");
    assert_eq!(refused["id"], 2);
    // Turning it off always works, and the channel stays open.
    let ok = device.request(json!({ "t": "push.set" })).await;
    assert_eq!(ok["t"], "push.ok");
    let bad = device
        .request(json!({ "t": "push.set", "push": { "service": "apns" } }))
        .await;
    assert_eq!(bad["code"], "bad_request");
    device.ping().await;
    gw.stop().await;
}

fn b64_decode(text: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text)
        .unwrap()
}

#[tokio::test]
async fn one_wait_is_one_notification() {
    let relay = Relay::start().await;
    let gw = Gateway::start_with(|opts, tuning| {
        opts.push_relay = Some(relay.url.clone());
        tuning.push_after_question = Duration::from_millis(400);
    })
    .await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, false);
    let (mut device, _, _) = gw.pair("owner").await;
    device
        .request(json!({ "t": "push.set", "id": 5, "push": target(&[7u8; 32]) }))
        .await;
    drop(device);
    offline(&gw).await;
    let set = |since: Option<&str>| {
        let wait = since.map(|since| wrapper_state::Wait {
            since: since.into(),
            kind: Some(wrapper_state::WaitKind::Question),
            agent: None,
            question: None,
        });
        wrapper_state::set_wait(&gw.state_dir, "SESSIONAAAAA", wait).unwrap();
    };
    // Answered at the computer at once.
    set(Some("1"));
    tokio::time::sleep(Duration::from_millis(150)).await;
    set(None);
    relay.quiet(0).await;
    relay.quiet(0).await;
    // A key that leaves the question as it is, before and after the notice.
    for _ in 0..2 {
        set(Some("2"));
        relay.received(1).await;
        set(None);
        relay.quiet(1).await;
    }
    set(Some("3"));
    relay.received(2).await;
}

/// The command travels only to who can answer, and only when a notification
/// may have buttons for it.
#[tokio::test]
async fn an_owner_can_answer_from_the_notification() {
    let relay = Relay::start().await;
    let gw = Gateway::start_with(|opts, tuning| {
        opts.push_relay = Some(relay.url.clone());
        tuning.pushes_per_minute = 100;
    })
    .await;
    let host = FakeHost::start("SESSIONAAAAA").await;
    gw.share(&host, "SESSIONAAAAA", true, true);
    let keys = [[7u8; 32], [8u8; 32]];
    for (role, key) in ["owner", "viewer"].iter().zip(&keys) {
        let (mut device, _, _) = gw.pair(role).await;
        device
            .request(json!({ "t": "push.set", "id": 5, "push": target(key) }))
            .await;
    }
    offline(&gw).await;

    let choice = |label: &str, role: &str| json!({ "label": label, "role": role });
    let (yes, no) = (choice("Yes", "allow"), choice("No", "deny"));
    let always = choice("Yes, always", "allow-always");
    let mut terminal = yes.clone();
    terminal["terminal"] = true.into();
    let long = format!("bun test {}", "a".repeat(300));
    let cases = [
        ("bun test", true, json!([always, yes, no]), Some((1, 2))),
        ("bun test", false, json!([yes, no]), None),
        ("bun test", true, json!([terminal, no]), None),
        ("bun test", true, json!([always, no]), None),
        ("rm -rf build", true, json!([yes, no]), None),
        ("gi\nt push\n--force", true, json!([yes, no]), None),
        (long.as_str(), true, json!([yes, no]), None),
    ];
    for (n, (command, complete, choices, buttons)) in cases.into_iter().enumerate() {
        relay.seen.lock().unwrap().clear();
        let id = format!("QUESTION{n}");
        *host.question.lock().unwrap() = Some(json!({
            "id": id, "text": command, "command": command, "complete": complete, "choices": choices,
        }));
        let wait = wrapper_state::Wait {
            since: n.to_string(),
            kind: Some(wrapper_state::WaitKind::Permission),
            agent: Some("Claude Code".into()),
            question: Some(id.clone()),
        };
        wrapper_state::set_wait(&gw.state_dir, "SESSIONAAAAA", Some(wait)).unwrap();
        let sent = relay.received(2).await;
        let open = |key: &[u8; 32]| -> Value {
            let mut texts = sent
                .iter()
                .filter_map(|body| open_push(key, &b64_decode(body["data"].as_str().unwrap())));
            serde_json::from_slice(&texts.next().unwrap()).unwrap()
        };
        let expected = buttons.map(
            |(allow, deny)| json!({ "id": id, "command": command, "allow": allow, "deny": deny }),
        );
        assert_eq!(
            open(&keys[0]).get("question"),
            expected.as_ref(),
            "{command}"
        );
        assert_eq!(open(&keys[1]).get("question"), None);
        wrapper_state::set_wait(&gw.state_dir, "SESSIONAAAAA", None).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
