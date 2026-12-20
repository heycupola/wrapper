# wrapper-gateway

The on-demand gateway that lets paired devices (the iOS viewer, another CLI) reach
shared Wrapper sessions on this machine. It speaks the protocol in
[`packages/protocol/GATEWAY.md`](../protocol/GATEWAY.md); that document is the
contract, and this crate implements its server side (sections 1 to 9 and 12).

The CLI (`apps/cli`) owns everything user facing: the commands, the control
client, spawning the daemon, QR codes, consent, and finding or downloading
`cloudflared`. This crate never prompts and never downloads.

## Using it

```rust
use std::time::Duration;
use wrapper_gateway::{GatewayOptions, run};

let opts = GatewayOptions {
    state_dir,                          // holds sessions-direct.json, gateway.json, gateway.lock
    data_dir,                           // holds identity.json, devices.json (<config>/gateway)
    bind: "0.0.0.0:9727".parse()?,      // the device listener; port 0 picks one
    name: "Can's MacBook".into(),       // sanitized to meet the protocol's name rules
    hosts: vec![],                      // extra advertised addresses (config gateway.hosts)
    tunnel_enabled: false,              // start the quick tunnel at startup
    cloudflared: resolve_cloudflared,   // fn(&Path) -> Result<Option<PathBuf>>, given data_dir
    idle_timeout: Duration::from_secs(60),
};
run(opts).await?; // a current-thread Tokio runtime is enough
```

`run` returns `Ok(())` after SIGINT, SIGTERM, `POST /v1/stop`, or
`idle_timeout` with no shared session, no pairing window, and no connected
device. It fails at startup if another gateway holds `<state>/gateway.lock`,
if `identity.json` is corrupt (the key is never replaced silently), or if a
listener cannot bind. SIGHUP is deliberately left alone so a detached daemon
survives its terminal.

Once both listeners are up it writes `<state>/gateway.json` (`GatewayState`:
`pid`, `port`, `startedAt`, `version`, `controlPort`, `controlToken`, mode
0600) and removes it on the way out. The CLI reads it to find and authenticate
to the control API.

The control API reply bodies are typed in `wrapper_gateway::api` (re-exported
at the crate root) so the CLI can deserialize them: `GatewayStatus`,
`TunnelInfo`/`TunnelStatus`, `PairingInfo`, `PairingTicket`, `PairingStatus`,
`DeviceInfo`, `SessionInfo`, `Role` and `ControlError`.

## Control API

`127.0.0.1` on an ephemeral port, `Authorization: Bearer <controlToken>` on
every request including status (`401`), and `403` for any `Origin` header or a
`Host` that is not `127.0.0.1`/`localhost`. Bodies are JSON objects of at most
4096 bytes with no unknown fields; an empty body counts as `{}`.

| Request                                     | Reply                                                                                                                              |
| ------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `GET /v1/status`                            | `{ pid, version, gatewayId, name, publicKey, port, bind, startedAt, addresses, tunnel, pairing, devices, sessions }`, no secrets   |
| `POST /v1/pairing` `{ role? }`              | `{ windowId, role, code, formattedCode, uri, expiresAt, addresses }`; `409 no_addresses`                                           |
| `GET /v1/pairing/<id>[?wait=ms]`            | `{ status: { state, expiresAt? \| deviceId? } }`; waits up to 60 s, 16 waiters at most (`429`)                                     |
| `DELETE /v1/pairing/<id>`                   | `{ ok: true }`, `404` unless open                                                                                                  |
| `GET /v1/devices`                           | `{ devices: [{ id, name, platform, role, createdAt, lastSeenAt, channels }] }`                                                     |
| `PATCH /v1/devices/<id>` `{ name }`         | `{ ok: true }`                                                                                                                     |
| `DELETE /v1/devices/<id>`                   | `{ ok: true }`, closes its channels with `4012`                                                                                    |
| `GET /v1/tunnel`, `PUT /v1/tunnel` `{ enabled }` | `{ tunnel: { status, url, error, enabled } }`; `409 unavailable` without a helper, `409 not_configured` for a bind it cannot reach |
| `POST /v1/stop`                             | `{ ok: true }`, then shutdown (channels close with `1001`)                                                                         |

In `status`, `devices` lists only devices with an open channel and `sessions`
only shared ones (`{ id, title, cwd, createdAt, guestInput, channels }`);
`pairing` is `{ open, role?, expiresAt? }`. `tunnel.enabled` means a helper is
being supervised; `url` is set only after it was verified.

## Device channel

The public listener answers `GET /v1/channel` (WebSocket upgrade) and
`GET /healthz`, and `404` to everything else. Each channel runs the Noise NK
handshake with the gateway's static key, then `pair` or `auth`, then
`sessions.list`/`watch`/`unwatch`, `session.open`, `ping`/`pong`. Nothing
trusts the peer address: traffic arriving through the tunnel from 127.0.0.1 is
treated like any other.

| Rule                                   | Value                                                                       |
| -------------------------------------- | --------------------------------------------------------------------------- |
| Handshake / opening deadline           | 10 s each, then `4002` / `4008`                                             |
| Keepalive                              | ping after 25 s of silence, close `4008` after 60 s                         |
| Pending channels / all channels        | 32 / 256, then HTTP `503`                                                   |
| Pairing window                         | 5 min, one use, invalidated after 5 wrong codes, 10 attempts/min in total   |
| Failed `auth`                          | 10/min in total, then `rate_limited` + `4008`; valid credentials still pass |
| Queued bytes to a device / to a host   | 4 MiB / 1 MiB, then `4008`                                                  |
| WebSocket message from a device        | one fragment (32785 bytes), else `4002`                                     |

Device to host, only `input` (with `rw` access), `resize` and `detach` for
the attached session are forwarded, rebuilt with `protocolVersion: 1` and
without `from`. Host to device, only valid `session.opened`, `output`,
`error` and `session.closed` frames pass; oversized `output` is split on a
character boundary. `viewer.caps` goes first and again whenever guest typing
changes. A message with both `t` and `type`, or neither as a string, is a
protocol error (`4002`). Invalid control messages get `bad_request`, which
also closes the channel (`4003`) before `pair`/`auth`.

Sessions come from `wrapper_state::list_sessions` (dead pids are dropped).
Only `shared` records are visible, and only through their loopback
`ws://127.0.0.1:<port>/?token=<localToken>`; an unreachable or refusing host
answers `not_found` and leaves the channel usable. The registry is watched by
`stat` (every 500 ms while a device is connected, every 5 s otherwise) plus a
full re-read every 5 s, so unshare (`4011`), end (`4001`), guest typing and
watcher pushes follow the registry without a hot poll.

## Files

| File                     | Contents                                                                       |
| ------------------------ | ------------------------------------------------------------------------------ |
| `<data>/identity.json`   | Gateway id, name, X25519 key pair. Created once; corrupt files stop startup.  |
| `<data>/devices.json`    | Devices with SHA-256 token hashes only. A corrupt file is moved aside.         |
| `<state>/gateway.json`   | `GatewayState`, present while running.                                         |
| `<state>/gateway.lock`   | Held for the process lifetime.                                                 |

All are written by `wrapper_state::write_private` (0600, atomic) in 0700
directories. `lastSeenAt` reaches disk at most every 10 minutes per device and
on shutdown.

## Addresses and the tunnel

Addresses follow section 9: private LAN IPv4 from `getifaddrs` (none for a
loopback bind, only the bound IP for a specific bind, virtual interfaces
skipped), the first Tailscale address, `hosts`, then the tunnel URL, at most
six. They are recomputed for status, pairing and `ready`, every 10 s while a
device is connected, and on tunnel changes, which are pushed as `addresses`.

The tunnel is a Cloudflare quick tunnel, started only when `tunnel_enabled` or
`PUT /v1/tunnel` asks for it. `cloudflared(&data_dir)` must return an already
verified binary; `Ok(None)` or an error leaves local operation untouched and
reports `status: "error"` with the message. The helper runs as
`cloudflared tunnel --no-autoupdate --url http://127.0.0.1:<port>`; its
output is read line by line (bounded) for the `https://<name>.trycloudflare.com`
URL and the registration line. The URL is advertised only after a Noise
handshake through `wss://<name>.trycloudflare.com/v1/channel` succeeds against
this gateway's own key, which also rules out DNS that has not propagated yet
(the NXDOMAIN seen with earlier prototypes). Exits restart with backoff
(1 s doubling to 60 s, reset after a 60 s run). Disabling or shutdown sends
SIGTERM, then SIGKILL after 3 s, and `kill_on_drop` is the last resort.

What the tests verify and what they do not: a fake `cloudflared` script
covers arguments, URL parsing, verification gating, advertising, restart with
backoff, and that the process is gone after disable and after stop; the
verification there is a real Noise handshake, but to `ws://127.0.0.1`. The
real `cloudflared` binary, Cloudflare's edge, DNS and TLS to
`*.trycloudflare.com` are never exercised by the tests (no network).

## Code map

| Module         | Role                                                                     |
| -------------- | ------------------------------------------------------------------------ |
| `daemon`       | `run`: lock, listeners, `gateway.json`, idle/signal loop, shutdown       |
| `gateway`      | Shared state behind one mutex (never held across an await), `Tuning`     |
| `channel`      | Public listener and the per-device channel state machine                 |
| `outbox`       | Bounded per-socket send queue, so no task waits on a slow peer           |
| `control`      | Control API                                                              |
| `pairing`      | Pairing windows and rate limiters                                        |
| `store`        | `identity.json` and `devices.json`                                       |
| `registry`     | Session registry snapshot, `stat` stamp, titles                          |
| `addresses`    | Interface discovery and the advertised list                              |
| `tunnel`       | `cloudflared` supervision and reachability check                         |
| `api`          | Public reply types                                                       |

## Development

```sh
cargo test -p wrapper-gateway
cargo fmt -p wrapper-gateway
cargo clippy -p wrapper-gateway --all-targets -- -D warnings
```

`src/tests/` starts real gateways on ephemeral ports in temp dirs with
shortened timings (`Tuning`), and drives them with a Noise device client, a
fake session host that checks its loopback token, and a raw HTTP client:
pairing, auth and rate limits, proxying, view-only and guest typing, unshare,
end and revoke, protocol violations, slow consumers, the control API rules,
file modes, idle exit, stop and restart, the tunnel with a fake helper, and
the `gateway-v1.json` vectors that can be replayed over a live socket.
`tests/signals.rs` uses only the public API and real SIGTERM/SIGINT.
`tests/vectors/` holds the published Noise vectors, kept for reference.

The fixture files in `packages/protocol/fixtures` were generated by the old
TypeScript package, which is gone; they are checked in and never regenerated
(GATEWAY.md section 11).
