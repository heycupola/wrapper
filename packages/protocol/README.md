# `@repo/protocol`

The single source of truth for the wire protocol spoken between every Wrapper
component:

```
wrapper shell-host  ◄── ws ──►  wrapper attach   (local, same machine)
        ▲                              ▲
        │                              │
        └────────── ws ────────── relay service ◄── ws ── remote attach / mobile app
```

All messages are JSON-encoded and validated with Zod. New frames emit
`protocolVersion: 1`; unversioned v0 frames remain readable for compatibility
with clients released before mobile.

Terminal traffic can travel over the relay WebSocket or, once negotiated, a
direct WebRTC data channel. The `signal` message carries the WebRTC offer/answer/
ICE payloads (relayed host↔viewer) used to establish that direct path.

## Exports

| Symbol                                                                                                                                                                                   | Where        | Notes                                 |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------ | ------------------------------------- |
| `WrapperMessage`, `WrapperMessageSchema`                                                                                                                                                 | `./messages` | The discriminated union               |
| `InputMessage`, `OutputMessage`, `ResizeMessage`, `AttachMessage`, `DetachMessage`, `SessionOpenedMessage`, `SessionClosedMessage`, `ErrorMessage`, `SignalMessage`, `ViewerCapsMessage` | `./messages` | Individual schemas + types            |
| `SessionId`, `SessionStatus`, `TerminalSize`                                                                                                                                             | `./session`  | Shared scalar types                   |
| `parseMessage(raw)`, `encodeMessage(msg)`                                                                                                                                                | `./codec`    | The only places JSON gets touched     |
| `createSessionId()`                                                                                                                                                                      | `./id`       | Crockford-like 12 char id, no I/L/O/U |
| `PROTOCOL_VERSION`, payload limit constants                                                                                                                                              | `./messages` | Mobile compatibility and DoS limits   |

## Design notes

- **JSON for now.** A binary codec (MessagePack / CBOR) is a single-file swap
  in `codec.ts` once profiling shows it matters.
- **`parseMessage` returns `null` on failure.** Callers decide whether to drop,
  log, or send an `error` message back to the peer. We do not throw.
- **Frames are bounded before parsing.** Raw frames, terminal data, errors, and
  WebRTC signals have explicit limits to protect the relay and clients.
- **Errors are first-class.** The `error` message lets the host tell a client
  about a malformed payload without dropping the connection.
- **Direction is documented in `messages.ts`.** Some messages are
  client→server (input/resize/attach/detach), others server→client (output,
  session.opened, session.closed, error, viewer.caps). Relays stamp `from` on
  `input`. Misdirected messages are silently ignored by the receiver.

## Gateway protocol

[`GATEWAY.md`](./GATEWAY.md) is the normative contract for the local-first
gateway (pairing, Noise-encrypted channels, devices). This package holds the
parts every implementation shares; the server, the Noise code and the device
client live in `@repo/gateway`.

| Symbol                                                                                                                                                         | Where                 | Notes                                                    |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------- | -------------------------------------------------------- |
| `GATEWAY_*`, `PAIRING_*` constants, close and error codes                                                                                                      | `./gateway-constants` | Ports, limits, timeouts, Noise protocol name, prologue   |
| `DeviceControlMessageSchema`, `GatewayControlMessageSchema`, `classifyDeviceMessage`, `classifyGatewayMessage`, `parse*ControlMessage`, `encodeControlMessage` | `./gateway-control`   | Section 4 control messages; parsers return `null`        |
| `encodePairingUri`, `parsePairingUri`, `generatePairingCode`, `normalizePairingCode`, `formatPairingCode`                                                      | `./gateway-pairing`   | Section 6; `parsePairingUri` returns `null`              |
| `normalizeGatewayAddress`, `classifyGatewayAddress`, `gatewayChannelUrl`                                                                                       | `./gateway-address`   | Section 2 canonical form, section 9 private/public       |
| `encodeBase64Url`, `decodeBase64Url`, `isValidDisplayName`                                                                                                     | `./gateway-encoding`  | Strict, canonical base64url; name rules from section 4.1 |

[`fixtures/gateway-v1.json`](./fixtures/gateway-v1.json) carries the
cross-language vectors (section 11). Regenerate with `bun run fixtures` in
`packages/gateway`; a test fails when the committed file is stale.
