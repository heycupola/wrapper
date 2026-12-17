# `wrapper-protocol`

The wire format shared by the gateway, the CLI's device client and, through
[`GATEWAY.md`](./GATEWAY.md), the SwiftUI viewer. Pure functions only: no
sockets, storage, CLI or server code. `GATEWAY.md` is normative; this crate
follows it.

## API

Everything is exported from the crate root. `Result<T>` is `anyhow::Result<T>`.

| Item                                                            | Purpose                                                                                                            |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `generate_keypair() -> Result<([u8; 32], [u8; 32])>`            | Fresh X25519 `(private, public)`.                                                                                   |
| `initiate(&public) -> Result<(Initiator, Vec<u8>)>`             | Device side: handshake message 1 for the gateway key.                                                               |
| `Initiator::finish(self, &reply) -> Result<Transport>`          | Device side: consume message 2.                                                                                      |
| `respond(&private, &first) -> Result<(Transport, Vec<u8>)>`     | Gateway side: consume message 1, return message 2.                                                                  |
| `Transport::encode(&mut self, &Value) -> Result<Vec<Vec<u8>>>`  | One JSON object as encrypted fragments; send each as one binary WebSocket message, in order.                        |
| `Transport::receive(&mut self, &[u8]) -> Result<Option<Value>>` | One received binary message; `Some` once a logical message completes. Checks size, UTF-8 and that it is an object. |
| `Pairing::parse(&str)`, `Pairing::uri(&self)`                   | `wrapper://pair` URIs (section 6).                                                                                  |
| `canonical_address`, `private_address`                          | Address canonical form (section 2) and the dial-first test (section 9).                                             |
| `valid_name`                                                    | Device and gateway name rules (section 4.1).                                                                       |
| `normalize_code`, `format_code`                                 | Pairing code matching and `XXXX-XXXX` display.                                                                      |
| `parse_control(&Value) -> Option<Value>`                        | Control message (section 4), unknown fields removed, addresses canonical.                                           |
| `valid_frame(&Value) -> bool`                                   | Session frame (section 5.1), including legacy `attach` and `signal`.                                                |
| Constants                                                       | Noise name, prologue, limits, ports, error and close codes.                                                         |

## Caller duties

- Only binary WebSocket messages reach `respond`, `finish` and `receive`; a
  text message is a protocol error (`4002`) handled by the socket layer.
- Every `Err` from the handshake or `Transport` means close with `4002`. A
  failed `Transport` refuses further use.
- `receive` does not classify. Exactly one of `t` and `type` must be a string,
  otherwise close `4002`. With `t`, call `parse_control`: `None` means answer
  `bad_request`. Also refuse `t` values the peer may not send. With `type`,
  drop frames for which `valid_frame` is false.

## Interoperability

- Noise is snow's `Noise_NK_25519_ChaChaPoly_SHA256` with prologue
  `wrapper-gateway/1` and empty payloads. Low-order X25519 keys are refused
  (the static key in `initiate`, both ephemerals) because they force an
  all-zero shared secret.
- JSON is encoded in insertion order (`serde_json` with `preserve_order`), so
  encoding a fixture's parsed value reproduces its bytes exactly.
- String limits count UTF-16 code units and whitespace follows ECMAScript, as
  the fixtures and the Swift viewer expect. Names count code points.

## Fixtures

[`fixtures/gateway-v1.json`](./fixtures/gateway-v1.json) (section 11) and
[`fixtures/wire-v1.json`](./fixtures/wire-v1.json) are frozen cross-language
vectors. Fixed ephemeral keys exist only in test builds.

```sh
cargo test -p wrapper-protocol
cargo fmt -p wrapper-protocol
cargo clippy -p wrapper-protocol --all-targets -- -D warnings
```
