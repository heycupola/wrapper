//! Byte-exact replay of the Noise sections of `fixtures/gateway-v1.json`.
//! These need fixed ephemeral keys, which only exist in test builds.

use serde_json::Value;
use snow::Builder;
use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use std::sync::LazyLock;

use crate::noise::{initiate_fixed, respond_fixed};
use crate::*;

static FIXTURE: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/gateway-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
});

fn primary() -> &'static Value {
    &FIXTURE["noise"]["handshakes"][0]
}

fn hex(value: &Value) -> Vec<u8> {
    let text = value.as_str().expect("hex string");
    assert!(text.len().is_multiple_of(2));
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn key(value: &Value) -> [u8; 32] {
    hex(value).try_into().unwrap()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().expect("array")
}

/// Runs the `primary` handshake with its fixed keys: `(device, gateway)`.
fn handshake() -> (Transport, Transport) {
    let h = primary();
    let (initiator, first) = initiate_fixed(
        &key(&h["responderStaticPublic"]),
        &key(&h["initiatorEphemeralPrivate"]),
    )
    .unwrap();
    assert_eq!(first, hex(&h["message1"]));
    let (gateway, reply) = respond_fixed(
        &key(&h["responderStaticPrivate"]),
        &first,
        &key(&h["responderEphemeralPrivate"]),
    )
    .unwrap();
    assert_eq!(reply, hex(&h["message2"]));
    (initiator.finish(&reply).unwrap(), gateway)
}

fn device_to_gateway(case: &Value) -> bool {
    match case["direction"].as_str() {
        Some("device-to-gateway") => true,
        Some("gateway-to-device") => false,
        other => panic!("unknown direction {other:?}"),
    }
}

/// What a caller does with a decoded logical message (section 3.3).
fn kind(value: &Value) -> Option<&'static str> {
    match (value["t"].is_string(), value["type"].is_string()) {
        (true, false) => Some("control"),
        (false, true) => Some("frame"),
        _ => None,
    }
}

fn public_of(private: &[u8]) -> Vec<u8> {
    let mut dh = DefaultResolver.resolve_dh(&DHChoice::Curve25519).unwrap();
    dh.set(private);
    dh.pubkey().to_vec()
}

#[test]
fn primary_keys_and_handshake_hash() {
    let h = primary();
    assert_eq!(hex(&h["prologue"]), PROLOGUE);
    for (private, public) in [
        ("responderStaticPrivate", "responderStaticPublic"),
        ("initiatorEphemeralPrivate", "initiatorEphemeralPublic"),
        ("responderEphemeralPrivate", "responderEphemeralPublic"),
    ] {
        assert_eq!(public_of(&hex(&h[private])), hex(&h[public]), "{public}");
    }
    assert_eq!(
        base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            hex(&h["responderStaticPublic"])
        ),
        h["responderStaticPublicBase64Url"].as_str().unwrap()
    );

    let (rs, s, ei, er) = (
        hex(&h["responderStaticPublic"]),
        hex(&h["responderStaticPrivate"]),
        hex(&h["initiatorEphemeralPrivate"]),
        hex(&h["responderEphemeralPrivate"]),
    );
    let builder = || {
        Builder::new(NOISE_NAME.parse().unwrap())
            .prologue(PROLOGUE)
            .unwrap()
    };
    let mut initiator = builder()
        .remote_public_key(&rs)
        .unwrap()
        .fixed_ephemeral_key_for_testing_only(&ei)
        .build_initiator()
        .unwrap();
    let mut responder = builder()
        .local_private_key(&s)
        .unwrap()
        .fixed_ephemeral_key_for_testing_only(&er)
        .build_responder()
        .unwrap();
    let (mut buf, mut out) = ([0u8; 64], [0u8; 64]);
    let n = initiator.write_message(&[], &mut buf).unwrap();
    responder.read_message(&buf[..n], &mut out).unwrap();
    let n = responder.write_message(&[], &mut buf).unwrap();
    initiator.read_message(&buf[..n], &mut out).unwrap();
    assert_eq!(initiator.get_handshake_hash(), hex(&h["handshakeHash"]));
    assert_eq!(responder.get_handshake_hash(), hex(&h["handshakeHash"]));
}

#[test]
fn transport_vectors_in_both_directions() {
    let (mut device, mut gateway) = handshake();
    let mut nonces = [0u64; 2];
    for entry in list(&primary()["transport"]) {
        let up = device_to_gateway(entry);
        let (tx, rx) = if up {
            (&mut device, &mut gateway)
        } else {
            (&mut gateway, &mut device)
        };
        assert_eq!(entry["nonce"].as_u64(), Some(nonces[up as usize]));
        nonces[up as usize] += 1;

        let plaintext = hex(&entry["plaintext"]);
        assert_eq!(
            plaintext,
            entry["plaintextUtf8"].as_str().unwrap().as_bytes()
        );
        let value: Value = serde_json::from_slice(&plaintext).unwrap();
        assert_eq!(
            serde_json::to_vec(&value).unwrap(),
            plaintext,
            "serialization is byte-exact"
        );

        let fragments = tx.encode(&value).unwrap();
        assert_eq!(fragments, vec![hex(&entry["wire"])]);
        assert_eq!(fragments[0][1..], hex(&entry["ciphertext"]));
        assert_eq!(fragments[0][..1], hex(&entry["flags"]));
        assert_eq!(rx.receive(&fragments[0]).unwrap(), Some(value));
    }
}

#[test]
fn framing_vectors() {
    for case in list(&FIXTURE["framing"]) {
        let name = case["name"].as_str().unwrap();
        assert_eq!(case["startNonce"], 0);
        let (mut device, mut gateway) = handshake();
        let (tx, rx) = if device_to_gateway(case) {
            (&mut device, &mut gateway)
        } else {
            (&mut gateway, &mut device)
        };

        let message = hex(&case["logicalMessage"]);
        assert_eq!(
            Some(message.len() as u64),
            case["logicalMessageLength"].as_u64()
        );
        let value: Value = serde_json::from_slice(&message).unwrap();
        assert_eq!(serde_json::to_vec(&value).unwrap(), message, "{name}");

        let expected = list(&case["fragments"]);
        let fragments = tx.encode(&value).unwrap();
        assert_eq!(fragments.len(), expected.len(), "{name}");
        for (index, (fragment, want)) in fragments.iter().zip(expected).enumerate() {
            assert_eq!(*fragment, hex(&want["wire"]), "{name} fragment {index}");
            assert_eq!(fragment[..1], hex(&want["flags"]));
            assert_eq!(
                Some((fragment.len() - 17) as u64),
                want["plaintextLength"].as_u64()
            );
            let received = rx.receive(fragment).unwrap();
            if index + 1 == fragments.len() {
                assert_eq!(received.as_ref(), Some(&value), "{name}");
            } else {
                assert_eq!(received, None, "{name} fragment {index}");
            }
        }
    }
}

#[test]
fn negative_vectors() {
    let h = primary();
    let mut checked = 0;
    for case in list(&FIXTURE["negative"]) {
        let name = case["name"].as_str().unwrap();
        let messages = list(&case["wireMessages"]);
        // Text frames never reach this crate: the WebSocket layer closes 4002.
        if messages.iter().any(|m| m["type"] != "binary") {
            continue;
        }
        let data: Vec<Vec<u8>> = messages.iter().map(|m| hex(&m["data"])).collect();
        match (case["stage"].as_str().unwrap(), device_to_gateway(case)) {
            ("handshake", true) => {
                let private = key(&h["responderStaticPrivate"]);
                assert!(respond(&private, &data[0]).is_err(), "{name}");
            }
            ("handshake", false) => {
                let (initiator, _) = initiate_fixed(
                    &key(&h["responderStaticPublic"]),
                    &key(&h["initiatorEphemeralPrivate"]),
                )
                .unwrap();
                assert!(initiator.finish(&data[0]).is_err(), "{name}");
                assert_eq!(case["expect"]["handshakeFails"], true);
            }
            ("transport", up) => {
                assert_eq!(case["expect"]["closeCode"], CLOSE_PROTOCOL_ERROR);
                let (mut device, mut gateway) = handshake();
                let rx = if up { &mut gateway } else { &mut device };
                let fails_at = case["expect"]["failsAtMessageIndex"]
                    .as_u64()
                    .map_or(data.len() - 1, |i| i as usize);
                for (index, message) in data.iter().enumerate() {
                    let result = rx.receive(message);
                    if index < fails_at {
                        assert!(matches!(result, Ok(None)), "{name} message {index}");
                    } else {
                        let rejected = match result {
                            Err(_) => true,
                            Ok(Some(value)) => kind(&value).is_none(),
                            Ok(None) => false,
                        };
                        assert!(rejected, "{name}");
                    }
                }
            }
            (stage, _) => panic!("unknown stage {stage}"),
        }
        checked += 1;
    }
    assert_eq!(checked, 11);
}

#[test]
fn published_noise_vectors() {
    let vectors = list(&FIXTURE["noise"]["publishedVectors"]["vectors"]);
    assert!(!vectors.is_empty());
    for vector in vectors {
        assert_eq!(vector["protocol_name"], NOISE_NAME);
        let (init_prologue, resp_prologue) =
            (hex(&vector["init_prologue"]), hex(&vector["resp_prologue"]));
        let (ie, irs) = (
            hex(&vector["init_ephemeral"]),
            hex(&vector["init_remote_static"]),
        );
        let (rs, re) = (hex(&vector["resp_static"]), hex(&vector["resp_ephemeral"]));
        let params = || NOISE_NAME.parse().unwrap();
        let mut initiator = Builder::new(params())
            .prologue(&init_prologue)
            .unwrap()
            .remote_public_key(&irs)
            .unwrap()
            .fixed_ephemeral_key_for_testing_only(&ie)
            .build_initiator()
            .unwrap();
        let mut responder = Builder::new(params())
            .prologue(&resp_prologue)
            .unwrap()
            .local_private_key(&rs)
            .unwrap()
            .fixed_ephemeral_key_for_testing_only(&re)
            .build_responder()
            .unwrap();
        let messages = list(&vector["messages"]);
        let (mut buf, mut out) = (vec![0u8; 65_535], vec![0u8; 65_535]);
        for (index, message) in messages[..2].iter().enumerate() {
            let (tx, rx) = if index == 0 {
                (&mut initiator, &mut responder)
            } else {
                (&mut responder, &mut initiator)
            };
            let n = tx
                .write_message(&hex(&message["payload"]), &mut buf)
                .unwrap();
            assert_eq!(buf[..n], hex(&message["ciphertext"]));
            let m = rx.read_message(&buf[..n], &mut out).unwrap();
            assert_eq!(out[..m], hex(&message["payload"]));
        }
        // The snow vector has no hash and an empty PSK list.
        if !vector["handshake_hash"].is_null() {
            assert_eq!(
                initiator.get_handshake_hash(),
                hex(&vector["handshake_hash"])
            );
        }
        for psks in ["init_psks", "resp_psks"] {
            assert!(vector[psks].as_array().is_none_or(Vec::is_empty));
        }
        let mut initiator = initiator.into_transport_mode().unwrap();
        let mut responder = responder.into_transport_mode().unwrap();
        for (index, message) in messages.iter().enumerate().skip(2) {
            let (tx, rx) = if index % 2 == 0 {
                (&mut initiator, &mut responder)
            } else {
                (&mut responder, &mut initiator)
            };
            let n = tx
                .write_message(&hex(&message["payload"]), &mut buf)
                .unwrap();
            assert_eq!(buf[..n], hex(&message["ciphertext"]));
            let m = rx.read_message(&buf[..n], &mut out).unwrap();
            assert_eq!(out[..m], hex(&message["payload"]));
        }
    }
}

#[test]
fn constants_match_fixture() {
    let c = &FIXTURE["constants"];
    assert_eq!(FIXTURE["protocolVersion"], PROTOCOL_VERSION);
    assert_eq!(c["noiseProtocolName"], NOISE_NAME);
    assert_eq!(c["prologueUtf8"].as_str().unwrap().as_bytes(), PROLOGUE);
    assert_eq!(c["defaultPort"], DEFAULT_PORT);
    assert_eq!(c["defaultDevPort"], DEFAULT_DEV_PORT);
    assert_eq!(c["channelPath"], CHANNEL_PATH);
    assert_eq!(c["handshakeMessageBytes"], HANDSHAKE_LEN);
    assert_eq!(c["maxFragmentPlaintextBytes"], MAX_FRAGMENT);
    assert_eq!(c["maxLogicalMessageBytes"], MAX_MESSAGE);
    assert_eq!(c["maxAddresses"], MAX_ADDRESSES);
    assert_eq!(
        c["pairingCodeAlphabet"].as_str().unwrap().as_bytes(),
        CODE_ALPHABET
    );
    assert_eq!(c["pairingCodeLength"], CODE_LENGTH);
    assert_eq!(c["errorCodes"], serde_json::json!(ERROR_CODES));
    let close = &c["closeCodes"];
    for (name, code) in [
        ("shuttingDown", CLOSE_SHUTTING_DOWN),
        ("sessionEnded", CLOSE_SESSION_ENDED),
        ("protocolError", CLOSE_PROTOCOL_ERROR),
        ("unauthorized", CLOSE_UNAUTHORIZED),
        ("timeout", CLOSE_TIMEOUT),
        ("sessionUnshared", CLOSE_SESSION_UNSHARED),
        ("deviceRevoked", CLOSE_DEVICE_REVOKED),
    ] {
        assert_eq!(close[name], code, "{name}");
    }
}
