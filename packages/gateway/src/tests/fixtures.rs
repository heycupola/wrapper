//! `packages/protocol/fixtures/gateway-v1.json` against a live gateway that
//! uses the fixture's static key. Vectors that depend on a fixed responder
//! ephemeral key cannot be replayed over a live socket; the protocol crate
//! covers them byte for byte.

use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use wrapper_protocol::{HANDSHAKE_LEN, parse_control};

use super::*;
use crate::util::b64;

fn fixtures() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/fixtures/gateway-v1.json"
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn wire(message: &Value) -> Message {
    let data = message["data"].as_str().unwrap();
    match message["type"].as_str() {
        Some("text") => Message::Text(data.into()),
        _ => Message::Binary(hex(data).into()),
    }
}

async fn fixture_gateway(primary: &Value) -> Gateway {
    let dir = tempfile::tempdir().unwrap();
    let mut opts = options(dir.path());
    // `push.set` is refused without a relay. Nothing waits here, so none is called.
    opts.push_relay = Some("http://127.0.0.1:9/push".into());
    private_dir(&opts.data_dir);
    let private: [u8; 32] = hex(primary["responderStaticPrivate"].as_str().unwrap())
        .try_into()
        .unwrap();
    wrapper_state::write_private(
        &opts.data_dir.join("identity.json"),
        &json!({
            "version": 1,
            "gatewayId": "gw_fixture00000",
            "name": "Fixture",
            "privateKey": b64(&private),
            "publicKey": primary["responderStaticPublicBase64Url"],
            "createdAt": "2026-01-01T00:00:00.000Z",
        }),
    )
    .unwrap();
    Gateway::launch(dir, opts, tuning()).await
}

/// The next gateway reply, which must itself be a valid control message.
async fn reply(device: &mut Device) -> Value {
    let value = device.recv().await;
    assert!(
        parse_control(&value).is_some(),
        "gateway sent an invalid message: {value}"
    );
    value
}

#[tokio::test]
async fn gateway_v1_fixtures_against_a_live_gateway() {
    let fixtures = fixtures();
    let primary = &fixtures["noise"]["handshakes"][0];
    assert_eq!(primary["name"], "primary");
    let gw = fixture_gateway(primary).await;
    let status = gw.status().await;
    assert_eq!(
        status["publicKey"],
        primary["responderStaticPublicBase64Url"]
    );
    assert_eq!(status["gatewayId"], "gw_fixture00000");

    // The fixture's message 1 is answered with a 48-byte message 2.
    let (mut ws, _) = tokio_tungstenite::connect_async(gw.url()).await.unwrap();
    ws.send(Message::Binary(
        hex(primary["message1"].as_str().unwrap()).into(),
    ))
    .await
    .unwrap();
    match ws.next().await {
        Some(Ok(Message::Binary(reply))) => assert_eq!(reply.len(), HANDSHAKE_LEN),
        other => panic!("no message 2: {other:?}"),
    }

    let mut replayed = 0;
    for vector in fixtures["negative"].as_array().unwrap() {
        if vector["direction"] != "device-to-gateway" {
            continue;
        }
        let name = vector["name"].as_str().unwrap();
        let expected = vector["expect"]["closeCode"].as_u64().unwrap() as u16;
        let mut ws = match vector["stage"].as_str() {
            Some("handshake") => tokio_tungstenite::connect_async(gw.url()).await.unwrap().0,
            // Transport vectors replay only where they do not depend on the
            // fixture's fixed ephemeral keys.
            _ if matches!(name, "fragment-too-short" | "text-frame-after-handshake") => {
                Device::connect(&gw).await.ws
            }
            _ => continue,
        };
        for message in vector["wireMessages"].as_array().unwrap() {
            ws.send(wire(message)).await.unwrap();
        }
        let code = loop {
            match tokio::time::timeout(WAIT, ws.next()).await.unwrap() {
                Some(Ok(Message::Close(frame))) => break frame.map_or(1005, |f| u16::from(f.code)),
                Some(Ok(_)) => {}
                other => panic!("{name}: {other:?}"),
            }
        };
        assert_eq!(code, expected, "{name}");
        replayed += 1;
    }
    assert_eq!(replayed, 5);

    // Control messages a device may send, valid and invalid, first on a fresh
    // channel (before pair/auth) and then on an authenticated one.
    let (mut ready, _, _) = gw.pair("owner").await;
    let ready_reply = |name: &str| format!("authenticated channel, {name}");
    for vector in fixtures["controlMessages"]["invalid"].as_array().unwrap() {
        if vector["direction"] != "device-to-gateway" {
            continue;
        }
        let name = vector["name"].as_str().unwrap();
        let message: Value = serde_json::from_str(vector["json"].as_str().unwrap()).unwrap();
        let mut device = Device::connect(&gw).await;
        device.send(message.clone()).await;
        match vector["expect"].as_str() {
            Some("invalid-control") => {
                let error = reply(&mut device).await;
                assert_eq!(error["code"], "bad_request", "{name}");
                assert_eq!(device.closed().await, 4003, "{name}");
                ready.send(message).await;
                let error = reply(&mut ready).await;
                assert_eq!(error["code"], "bad_request", "{}", ready_reply(name));
            }
            Some("protocol-error") => assert_eq!(device.closed().await, 4002, "{name}"),
            other => panic!("{name}: unknown expectation {other:?}"),
        }
    }
    ready.ping().await;

    for vector in fixtures["controlMessages"]["valid"].as_array().unwrap() {
        if vector["direction"] != "device-to-gateway" {
            continue;
        }
        let name = vector["name"].as_str().unwrap();
        let message: Value = serde_json::from_str(vector["json"].as_str().unwrap()).unwrap();
        let mut device = Device::connect(&gw).await;
        device.send(message.clone()).await;
        let t = message["t"].as_str().unwrap();
        if matches!(t, "pair" | "auth") {
            // No window is open and the fixture device is unknown.
            let error = reply(&mut device).await;
            assert_eq!(error["t"], "error", "{name}");
            assert!(
                ["invalid_code", "expired_code", "unknown_device"]
                    .contains(&error["code"].as_str().unwrap()),
                "{name}: {error}"
            );
            assert_eq!(device.closed().await, 4003, "{name}");
        } else {
            ready.send(message.clone()).await;
            if t == "pong" || t == "sessions.unwatch" {
                ready.ping().await;
                continue;
            }
            let answer = reply(&mut ready).await;
            if t == "session.open" || t == "session.answer" {
                assert_eq!(answer["code"], "not_found", "{name}: {answer}");
            } else {
                assert_ne!(answer["t"], "error", "{name}: {answer}");
            }
            if let Some(id) = message.get("id") {
                assert_eq!(&answer["id"], id, "{name}");
            }
        }
    }
    gw.stop().await;
}
