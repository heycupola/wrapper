//! Non-cryptographic sections of `gateway-v1.json` and the legacy `wire-v1.json`.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use std::collections::HashSet;
use wrapper_protocol::{
    Pairing, canonical_address, format_code, normalize_code, parse_control, private_address,
    valid_frame,
};

fn load(name: &str) -> Value {
    let path = format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().expect("array")
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not a string"))
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn case_names_are_unique() {
    let fixture = load("gateway-v1.json");
    for section in [
        &fixture["controlMessages"]["valid"],
        &fixture["controlMessages"]["invalid"],
        &fixture["pairingUris"]["valid"],
        &fixture["pairingUris"]["invalid"],
        &fixture["negative"],
        &fixture["framing"],
    ] {
        let names: Vec<&str> = list(section).iter().map(|c| str_of(c, "name")).collect();
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    }
}

#[test]
fn control_messages_parse_and_strip_unknown_fields() {
    let fixture = load("gateway-v1.json");
    let valid = list(&fixture["controlMessages"]["valid"]);
    assert_eq!(valid.len(), 36);
    for case in valid {
        let value = json(str_of(case, "json"));
        assert_eq!(
            parse_control(&value).as_ref(),
            Some(&case["parsed"]),
            "{}",
            case["name"]
        );
        assert!(!valid_frame(&value));
    }
}

#[test]
fn control_messages_rejected() {
    let fixture = load("gateway-v1.json");
    let invalid = list(&fixture["controlMessages"]["invalid"]);
    assert_eq!(invalid.len(), 31);
    for case in invalid {
        let name = str_of(case, "name");
        let value = json(str_of(case, "json"));
        assert_eq!(parse_control(&value), None, "{name}");
        let control_kind = value["t"].is_string() && !value["type"].is_string();
        match str_of(case, "expect") {
            "invalid-control" => assert!(control_kind, "{name} should answer bad_request"),
            "protocol-error" => assert!(!control_kind, "{name} should close 4002"),
            other => panic!("unknown expectation {other}"),
        }
    }
}

fn expected_pairing(parsed: &Value) -> Pairing {
    assert_eq!(parsed["version"], 1);
    let key = URL_SAFE_NO_PAD.decode(str_of(parsed, "publicKey")).unwrap();
    Pairing {
        public_key: key.try_into().unwrap(),
        code: str_of(parsed, "code").to_owned(),
        name: str_of(parsed, "name").to_owned(),
        addresses: list(&parsed["addresses"])
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect(),
    }
}

#[test]
fn pairing_uris_parse_and_round_trip() {
    let fixture = load("gateway-v1.json");
    for case in list(&fixture["pairingUris"]["valid"]) {
        let name = str_of(case, "name");
        let uri = str_of(case, "uri");
        let pairing = Pairing::parse(uri).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert_eq!(pairing, expected_pairing(&case["parsed"]), "{name}");
        let encoded = pairing.uri().unwrap();
        assert_eq!(Pairing::parse(&encoded).unwrap(), pairing, "{name}");
        if matches!(name, "basic" | "unicode-name-and-six-addresses") {
            assert_eq!(encoded, uri, "{name} is already in encoder form");
        }
    }
}

#[test]
fn pairing_uris_rejected() {
    let fixture = load("gateway-v1.json");
    let invalid = list(&fixture["pairingUris"]["invalid"]);
    assert_eq!(invalid.len(), 24);
    for case in invalid {
        assert!(
            Pairing::parse(str_of(case, "uri")).is_err(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn pairing_codes() {
    let fixture = load("gateway-v1.json");
    for case in list(&fixture["pairingUris"]["codes"]) {
        let input = str_of(case, "input");
        assert_eq!(
            normalize_code(input).as_deref(),
            case["normalized"].as_str(),
            "{input}"
        );
        assert_eq!(
            format_code(input).as_deref(),
            case["formatted"].as_str(),
            "{input}"
        );
    }
}

#[test]
fn addresses_normalise_and_classify() {
    let fixture = load("gateway-v1.json");
    for case in list(&fixture["addresses"]["valid"]) {
        let input = str_of(case, "input");
        assert_eq!(
            canonical_address(input).unwrap(),
            str_of(case, "normalized"),
            "{input}"
        );
        assert_eq!(
            private_address(input),
            str_of(case, "class") == "private",
            "{input}"
        );
    }
    for input in list(&fixture["addresses"]["invalid"]) {
        let input = input.as_str().unwrap();
        assert!(canonical_address(input).is_err(), "{input}");
        assert!(!private_address(input), "{input}");
    }
}

#[test]
fn legacy_wire_fixtures() {
    let fixture = load("wire-v1.json");
    assert_eq!(fixture["fixtureFormatVersion"], 1);
    assert_eq!(fixture["protocolVersion"], 1);
    for case in list(&fixture["valid"]) {
        let name = str_of(case, "name");
        let wire = str_of(case, "wire");
        let value = json(wire);
        assert!(valid_frame(&value), "{name}");
        assert_eq!(value["type"], case["expectedType"], "{name}");
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            wire,
            "{name} re-encodes byte for byte"
        );
        assert_eq!(parse_control(&value), None, "{name}");
    }
    for case in list(&fixture["invalid"]) {
        let name = str_of(case, "name");
        let valid =
            serde_json::from_str::<Value>(str_of(case, "wire")).is_ok_and(|v| valid_frame(&v));
        assert!(!valid, "{name}");
    }
}

fn hex<const N: usize>(text: &str) -> [u8; N] {
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect();
    bytes.try_into().expect("length")
}

#[test]
fn notifications_seal_and_open() {
    use wrapper_protocol::{MAX_PUSH_SEALED, PUSH_AAD, open_push, seal_push};
    let fixture = load("push-v1.json");
    assert_eq!(str_of(&fixture, "associatedDataUtf8").as_bytes(), PUSH_AAD);
    assert_eq!(fixture["maxSealedBytes"], MAX_PUSH_SEALED);
    let sealed = list(&fixture["sealed"]);
    assert_eq!(sealed.len(), 4);
    for case in sealed {
        let name = str_of(case, "name");
        let key = hex::<32>(str_of(case, "key"));
        assert_eq!(URL_SAFE_NO_PAD.encode(key), str_of(case, "keyBase64Url"));
        let text = str_of(case, "plaintextUtf8").as_bytes();
        let bytes = seal_push(&key, &hex::<12>(str_of(case, "nonce")), text).unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.encode(&bytes),
            str_of(case, "sealedBase64Url"),
            "{name}"
        );
        assert_eq!(open_push(&key, &bytes).as_deref(), Some(text), "{name}");
    }
    let rejected = list(&fixture["rejected"]);
    assert_eq!(rejected.len(), 6);
    for case in rejected {
        let bytes = URL_SAFE_NO_PAD
            .decode(str_of(case, "sealedBase64Url"))
            .unwrap();
        let key = hex::<32>(str_of(case, "key"));
        assert_eq!(open_push(&key, &bytes), None, "{}", case["name"]);
    }
    assert!(seal_push(&[0; 32], &[0; 12], &[b'x'; 997]).is_err());
    assert!(seal_push(&[0; 32], &[0; 12], &[b'x'; 996]).is_ok());
}

#[test]
fn risky_commands() {
    use wrapper_protocol::{RISK_WORDS, risks};
    let fixture = load("risk-v1.json");
    let words: serde_json::Map<String, Value> = RISK_WORDS
        .iter()
        .map(|(name, list)| ((*name).to_owned(), (*list).into()))
        .collect();
    assert_eq!(fixture["words"], Value::Object(words));
    let wrong: Vec<String> = list(&fixture["cases"])
        .iter()
        .filter_map(|case| {
            let command = str_of(case, "command");
            let found: Value = risks(command).iter().map(|risk| risk.as_str()).collect();
            (found != case["risks"]).then(|| format!("{command:?}: {found}, not {}", case["risks"]))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Bounded, whatever it is given.
    assert_eq!(risks(&"$(".repeat(20_000)).len(), 1);
    assert_eq!(risks(&"bash -c '".repeat(2_000)).len(), 1);
    let env = "env ".repeat(600);
    assert_eq!(risks(&format!("{env}\"{env}'{env} rm x'\"")).len(), 1);
}
