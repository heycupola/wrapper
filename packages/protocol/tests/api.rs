use serde_json::{Value, json};
use wrapper_protocol::*;

fn connect() -> (Transport, Transport) {
    let (private, public) = generate_keypair().unwrap();
    let (initiator, first) = initiate(&public).unwrap();
    assert_eq!(first.len(), HANDSHAKE_LEN);
    let (gateway, reply) = respond(&private, &first).unwrap();
    assert_eq!(reply.len(), HANDSHAKE_LEN);
    (initiator.finish(&reply).unwrap(), gateway)
}

fn send(tx: &mut Transport, rx: &mut Transport, value: &Value) -> usize {
    let fragments = tx.encode(value).unwrap();
    let (last, rest) = fragments.split_last().unwrap();
    for fragment in rest {
        assert_eq!(fragment[0], 0x00);
        assert_eq!(rx.receive(fragment).unwrap(), None);
    }
    assert_eq!(last[0], 0x01);
    assert_eq!(rx.receive(last).unwrap().as_ref(), Some(value));
    fragments.len()
}

/// libsodium's blocklist: every encoding of a point of order 1, 2, 4 or 8.
const LOW_ORDER: [&str; 7] = [
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000000",
    "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
    "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
];

fn low_order_keys() -> Vec<[u8; 32]> {
    LOW_ORDER
        .iter()
        .flat_map(|hex| {
            let mut key = [0u8; 32];
            for (i, byte) in key.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
            }
            let mut high = key;
            high[31] |= 0x80;
            [key, high]
        })
        .collect()
}

#[test]
fn types_are_send() {
    fn send<T: Send + 'static>() {}
    send::<Initiator>();
    send::<Transport>();
}

#[test]
fn keypairs_are_fresh() {
    let (a, pa) = generate_keypair().unwrap();
    let (b, pb) = generate_keypair().unwrap();
    assert_ne!(a, b);
    assert_ne!(pa, pb);
}

#[test]
fn unicode_both_directions() {
    let (mut device, mut gateway) = connect();
    let up = json!({"protocolVersion": 1, "type": "input", "sessionId": "4J8K2PQ7XYZA", "data": "héllo 🙂 \u{1b}[A\r"});
    let down = json!({"t": "ready", "role": "owner", "gateway": {"id": "gw_Qm9yZWFsaXNt", "name": "Can’s Mac 🙂", "version": "0.3.0", "protocol": 1}, "addresses": []});
    for _ in 0..3 {
        assert_eq!(send(&mut device, &mut gateway, &up), 1);
        assert_eq!(send(&mut gateway, &mut device, &down), 1);
    }
}

#[test]
fn multi_fragment_messages_split_characters() {
    let (mut device, mut gateway) = connect();
    // 3-byte and 4-byte characters land on fragment boundaries.
    let data = "€🙂x".repeat(13_000);
    let value =
        json!({"protocolVersion": 1, "type": "output", "sessionId": "4J8K2PQ7XYZA", "data": data});
    let bytes = serde_json::to_vec(&value).unwrap().len();
    assert!(bytes > 3 * MAX_FRAGMENT && bytes <= MAX_MESSAGE);
    assert_eq!(send(&mut gateway, &mut device, &value), 4);
    assert_eq!(send(&mut device, &mut gateway, &value), 4);
}

#[test]
fn message_size_limit() {
    let (mut device, mut gateway) = connect();
    let overhead = serde_json::to_vec(&json!({"d": ""})).unwrap().len();
    let exact = json!({"d": "x".repeat(MAX_MESSAGE - overhead)});
    assert_eq!(send(&mut device, &mut gateway, &exact), 4);
    let over = json!({"d": "x".repeat(MAX_MESSAGE - overhead + 1)});
    assert!(device.encode(&over).is_err());
    // A refused oversized message consumed no nonce.
    send(&mut device, &mut gateway, &json!({"t": "ping"}));
}

#[test]
fn encode_requires_an_object() {
    let (mut device, _) = connect();
    for value in [json!([]), json!("x"), json!(1), Value::Null] {
        assert!(device.encode(&value).is_err());
    }
}

#[test]
fn low_order_keys_are_rejected() {
    let (private, _) = generate_keypair().unwrap();
    for key in low_order_keys() {
        assert!(initiate(&key).is_err());

        let mut first = key.to_vec();
        first.extend([0u8; 16]);
        let err = respond(&private, &first).unwrap_err();
        assert!(format!("{err:#}").contains("low-order"), "{err:#}");

        let (_, public) = generate_keypair().unwrap();
        let (initiator, _) = initiate(&public).unwrap();
        let err = initiator.finish(&first).unwrap_err();
        assert!(format!("{err:#}").contains("low-order"), "{err:#}");
    }
}

#[test]
fn handshake_rejects_bad_messages() {
    let (private, public) = generate_keypair().unwrap();
    let (_, first) = initiate(&public).unwrap();
    assert!(respond(&private, &first[..47]).is_err());
    let mut long = first.clone();
    long.push(0);
    assert!(respond(&private, &long).is_err());
    let mut tampered = first.clone();
    tampered[40] ^= 1;
    assert!(respond(&private, &tampered).is_err());

    // Message 1 for a different gateway key does not decrypt.
    let (other, _) = generate_keypair().unwrap();
    assert!(respond(&other, &first).is_err());

    let (initiator, first) = initiate(&public).unwrap();
    let (_, mut reply) = respond(&private, &first).unwrap();
    reply[47] ^= 1;
    assert!(initiator.finish(&reply).is_err());
}

#[test]
fn reply_from_another_session_is_rejected() {
    let (private, public) = generate_keypair().unwrap();
    let (a, _) = initiate(&public).unwrap();
    let (_, first_b) = initiate(&public).unwrap();
    let (_, reply_b) = respond(&private, &first_b).unwrap();
    assert!(a.finish(&reply_b).is_err());
}

#[test]
fn pairing_uri_encoding() {
    let pairing = Pairing {
        public_key: [0xab; 32],
        code: "abcd-efgh".into(),
        name: "Can's Mac & co".into(),
        addresses: vec![
            "ws://10.0.0.2:9727".into(),
            "WSS://X.trycloudflare.com:443/".into(),
        ],
    };
    let uri = pairing.uri().unwrap();
    assert_eq!(
        uri,
        "wrapper://pair?v=1&k=q6urq6urq6urq6urq6urq6urq6urq6urq6urq6urq6s&c=ABCDEFGH\
         &n=Can's%20Mac%20%26%20co&a=ws%3A%2F%2F10.0.0.2%3A9727&a=wss%3A%2F%2Fx.trycloudflare.com"
    );
    let parsed = Pairing::parse(&uri).unwrap();
    assert_eq!(parsed.code, "ABCDEFGH");
    assert_eq!(parsed.name, pairing.name);
    assert_eq!(
        parsed.addresses,
        ["ws://10.0.0.2:9727", "wss://x.trycloudflare.com"]
    );

    let bad = |edit: fn(&mut Pairing)| {
        let mut p = pairing.clone();
        edit(&mut p);
        assert!(p.uri().is_err());
    };
    bad(|p| p.code = "ABC".into());
    bad(|p| p.code = "ABCDEFGI".into());
    bad(|p| p.name = "\u{7}".into());
    bad(|p| p.name = " ".into());
    bad(|p| p.addresses.clear());
    bad(|p| p.addresses = vec!["ws://10.0.0.1:1".into(); 7]);
    bad(|p| p.addresses = vec!["http://10.0.0.1".into()]);
}

#[test]
fn pairing_uri_parse_edges() {
    let base = "wrapper://pair?v=1&k=aRWo_7NPPryTVN3gMf8itTAVvGCTZceiPCvU2nmGuUM&c=7N4KW02M&n=box&a=ws://10.0.0.1:9727";
    assert!(Pairing::parse(base).is_ok());
    assert!(
        Pairing::parse(&format!("  {base}\n")).is_ok(),
        "surrounding whitespace is trimmed"
    );
    assert!(Pairing::parse(&base.replace("wrapper://pair", "WRAPPER://PAIR")).is_ok());
    assert!(
        Pairing::parse(&format!("{base}&")).is_err(),
        "empty parameter"
    );
    assert!(Pairing::parse(&format!("{base}&=x")).is_err(), "empty name");
    assert!(Pairing::parse(&format!("{base}&x")).is_err(), "no `=`");
    assert!(
        Pairing::parse(&format!("{base}&x=%zz")).is_err(),
        "unknown params are still decoded"
    );
    assert!(
        Pairing::parse(&format!("{base}&n=box")).is_err(),
        "repeated n"
    );
    assert!(Pairing::parse(&base.replace("n=box", "n=%2B%20")).is_ok());
    assert!(Pairing::parse(&base.replace("n=box", "n=%+1")).is_err());
    assert!(
        Pairing::parse(&format!("{base}&x={}", "a".repeat(2048))).is_err(),
        "too long"
    );
    // Seven raw addresses are too many even when they dedupe to one.
    let seven = format!("{base}{}", "&a=ws://10.0.0.1:9727".repeat(6));
    assert!(Pairing::parse(&seven).is_err());
    let six = format!("{base}{}", "&a=ws://10.0.0.1:9727".repeat(5));
    assert_eq!(
        Pairing::parse(&six).unwrap().addresses,
        ["ws://10.0.0.1:9727"]
    );
}

#[test]
fn names() {
    assert!(valid_name("Can’s iPhone"));
    assert!(valid_name(&"🙂".repeat(64)));
    assert!(!valid_name(&"🙂".repeat(65)));
    assert!(!valid_name(""));
    assert!(!valid_name("   "));
    assert!(!valid_name("\u{a0}\u{feff}\u{3000}"));
    assert!(!valid_name("tab\there"));
    assert!(!valid_name("abc\u{202e}evil"));
    assert!(!valid_name("iso\u{2066}late"));
    assert!(!valid_name("c1\u{85}"));
    assert!(!valid_name("del\u{7f}"));
}

#[test]
fn addresses() {
    assert_eq!(
        canonical_address("ws://LOCALHOST:80/").unwrap(),
        "ws://localhost"
    );
    assert_eq!(
        canonical_address("ws://[::1]:9727").unwrap(),
        "ws://[::1]:9727"
    );
    assert!(canonical_address(&format!("ws://{}.com", "a".repeat(250))).is_err());
    assert!(canonical_address("ws://a\\b").is_err());
    assert!(canonical_address("ws://a//").is_err());
    assert!(canonical_address("wss:///").is_err());
    assert!(private_address("ws://localhost:9727"));
    assert!(private_address("ws://[::1]:9727"));
    assert!(private_address("ws://100.64.0.1"));
    assert!(private_address("ws://100.127.255.255"));
    assert!(!private_address("ws://100.63.255.255"));
    assert!(!private_address("ws://192.169.0.1"));
    assert!(!private_address("wss://local"));
}

#[test]
fn control_id_and_normalisation() {
    let parse = |v: Value| parse_control(&v);
    assert_eq!(
        parse(json!({"t": "ping", "id": 1.0})),
        Some(json!({"t": "ping", "id": 1}))
    );
    assert!(parse(json!({"t": "ping", "id": 9_007_199_254_740_991u64})).is_some());
    assert!(parse(json!({"t": "ping", "id": 9_007_199_254_740_992u64})).is_none());
    assert!(parse(json!({"t": "ping", "id": -1})).is_none());
    assert!(parse(json!({"t": "ping", "id": null})).is_none());
    assert!(parse(json!({"t": "ping", "type": "input"})).is_none());
    assert_eq!(
        parse(json!({"t": "pong", "type": 5})),
        Some(json!({"t": "pong"}))
    );

    let ready = json!({
        "t": "ready", "role": "owner", "extra": true,
        "gateway": {"id": "gw_Qm9yZWFsaXNt", "name": "box", "version": "1", "protocol": 1.0, "x": 1},
        "addresses": ["WSS://GW.Example.com:443/", "wss://gw.example.com"],
    });
    assert_eq!(
        parse(ready),
        Some(json!({
            "t": "ready", "role": "owner",
            "gateway": {"id": "gw_Qm9yZWFsaXNt", "name": "box", "version": "1", "protocol": 1},
            "addresses": ["wss://gw.example.com", "wss://gw.example.com"],
        }))
    );
    let pair = |device: Value| parse(json!({"t": "pair", "code": "7N4KW02M", "device": device}));
    assert_eq!(
        pair(json!({"name": "x", "platform": "ios", "model": "15"})),
        Some(json!({"t": "pair", "code": "7N4KW02M", "device": {"name": "x", "platform": "ios"}}))
    );
    assert!(pair(json!({"name": "x", "platform": "ios", "app": "1".repeat(33)})).is_none());
    assert!(pair(json!({"name": "x", "platform": "a234567890123456"})).is_some());
    assert!(pair(json!({"name": "x", "platform": "a2345678901234567"})).is_none());
    assert!(pair(json!({"name": "x", "platform": "1os"})).is_none());
    assert!(
        parse(json!({"t": "pair", "code": "", "device": {"name": "x", "platform": "ios"}}))
            .is_none()
    );
    assert!(parse(json!({"t": "session.open", "sessionId": ""})).is_none());
    assert!(
        parse(json!({"t": "error", "code": "not_found", "message": "x".repeat(1025)})).is_none()
    );
    assert!(parse(json!({"t": "sessions", "sessions": [{"id": "a", "title": "", "shell": "", "cwd": "", "createdAt": "", "access": "rw"}]})).is_some());
    assert!(parse(json!({"t": "sessions", "sessions": [{"id": "a", "title": "", "shell": "", "cwd": "", "access": "rw"}]})).is_none());
}

#[test]
fn frame_limits() {
    let input = |data: String| json!({"type": "input", "sessionId": "ABCDEFGHJKLM", "data": data});
    assert!(valid_frame(&input("x".repeat(MAX_TERMINAL_DATA))));
    assert!(!valid_frame(&input("x".repeat(MAX_TERMINAL_DATA + 1))));
    // Limits count UTF-16 code units: each emoji is two.
    assert!(valid_frame(&input("🙂".repeat(MAX_TERMINAL_DATA / 2))));
    assert!(!valid_frame(&input("🙂".repeat(MAX_TERMINAL_DATA / 2 + 1))));

    let closed =
        |code: Value| json!({"type": "session.closed", "sessionId": "a", "exitCode": code});
    assert!(valid_frame(&closed(Value::Null)));
    assert!(valid_frame(&closed(json!(-1))));
    assert!(!valid_frame(&closed(json!(1.5))));
    assert!(!valid_frame(
        &json!({"type": "session.closed", "sessionId": "a"})
    ));

    let resize = |cols: Value| json!({"type": "resize", "sessionId": "a", "size": {"cols": cols, "rows": 24}});
    assert!(valid_frame(&resize(json!(80.0))));
    assert!(!valid_frame(&resize(json!(0))));
    assert!(!valid_frame(&resize(json!(1.5))));

    let caps = json!({"type": "viewer.caps", "sessionId": "a", "peerId": "p", "canInput": true});
    assert!(valid_frame(&caps));
    let mut bad = caps.clone();
    bad["isOwner"] = json!("yes");
    assert!(!valid_frame(&bad));

    assert!(valid_frame(
        &json!({"type": "error", "code": "internal", "message": ""})
    ));
    assert!(!valid_frame(
        &json!({"type": "error", "sessionId": "", "code": "internal", "message": ""})
    ));
    assert!(!valid_frame(
        &json!({"type": "output", "sessionId": "a", "data": "", "to": ""})
    ));
    assert!(!valid_frame(
        &json!({"protocolVersion": null, "type": "attach", "sessionId": "a"})
    ));
    assert!(!valid_frame(
        &json!({"type": "detach", "sessionId": "a".repeat(65)})
    ));
}
