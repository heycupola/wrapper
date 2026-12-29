# Architecture

One Rust executable, `wrapper`, can host a terminal, run the gateway, or
attach as a viewer. The **session host** owns the running program. The
**gateway** handles paired devices. Stopping the gateway doesn't stop the
program because the session host is a separate process.

## Processes

Follow a session from a local shell to a paired phone:

1. **Start.** `wrapper run -- sh` creates a pseudo-terminal (PTY) and runs
   `sh` inside it. The original terminal talks directly to this session host.
   No gateway is required.
2. **Register.** The host binds a WebSocket listener on `127.0.0.1` and
   records the session in `sessions-direct.json`. A second terminal running
   `wrapper attach` reads the private registry and connects to that listener.
3. **Share.** `Ctrl+\` then `s` starts or reuses the gateway and marks the
   session shared. Only shared entries appear in the gateway's session list.
   `wrapper share` starts with sharing enabled if the gateway starts.
4. **Pair.** A one-use QR code or link gives the device the host's public
   key, candidate addresses, and a pairing code. After pairing, the device
   uses its own credential on future connections. Pairing can also happen
   before any session exists.
5. **Open.** The viewer connects to the gateway over an
   [available network path](transports.md). The gateway checks the device
   and the session, then connects to that session's loopback listener.
   It forwards terminal frames and enforces the device's typing permissions.

All viewers share the same PTY. The host takes the smallest row and column
counts across the attached displays and resizes the PTY as viewers join,
resize, and leave. There is no hosted recording or separate shell per device.

The host runs the program's output through a terminal model of its own, which
holds the current screen and the scrollback in memory. A paired device gets
the [difference to the last screen it confirmed](transports.md#slow-and-unreliable-networks).
Local viewers and devices with an older version get the raw output, starting
with a bounded replay of recent output.

## Three different listeners

| Listener | Used by | Access |
| --- | --- | --- |
| Session, `127.0.0.1` on a per-session port | Local attach and the gateway | Random session token in `sessions-direct.json` |
| Gateway, `0.0.0.0:9727` by default | Paired computers and the iOS viewer | Device channel at `/v1/channel`, with Noise encryption and pairing or device authentication |
| Gateway control, `127.0.0.1` on a separate free port | Local management commands | Control token in `gateway.json` |

The device never needs the local session or control tokens. Each device
channel carries at most one open session. The public `GET /healthz` check
doesn't list sessions or grant access. See [Security and privacy](../configuration/security.md).

## Session and gateway lifetimes

The registry includes `shared` and `guestInput` flags for each live session.
Writers hold a lock and replace the file atomically. The gateway uses these
flags to update access for connected viewers.

- **Detach:** one viewer leaves. The program and other viewers continue.
- **Unshare:** the host clears both flags. The gateway closes remote
  channels to that session. Its local listener stays open.
- **Revoke:** the gateway removes one device's record and disconnects its
  channels. Other devices are unaffected.
- **Stop the gateway:** all remote channels close. Share flags remain in
  the registry, and [pairings](../configuration/environment.md#directories)
  remain on disk.
- **Exit the program:** the host closes the PTY and removes the session.
  There is no session to reattach to after that.

One gateway serves a user's sessions in each [environment](../configuration/environment.md#development-mode).
It exits after about 60 seconds with no shared sessions, open pairing window,
or connected devices.

## Workspace

The repository is a Cargo workspace (edition 2024, Rust 1.89 or newer).

| Path                 | Crate              | Role                                                   |
| -------------------- | ------------------ | ------------------------------------------------------ |
| `apps/cli`           | `wrapper`          | The command-line binary                                 |
| `packages/terminal`  | `wrapper-terminal` | Session host, PTY, terminal model and screen sync        |
| `packages/gateway`   | `wrapper-gateway`  | Gateway server, pairing, devices, tunnel provider       |
| `packages/protocol`  | `wrapper-protocol` | Wire format shared by the gateway and device clients    |
| `packages/state`     | `wrapper-state`    | Private, atomically written per-user files              |
| `tools/xtask`        | `xtask`            | Release packaging, network test, and cross-site checks  |
| `apps/web`           |                    | Static website for `wrapper.sh`, built with Astro       |
| `apps/docs`          |                    | This documentation, built with mdBook                   |

The gateway uses Tokio and Axum for networking and `snow` for Noise.
The SwiftUI viewer lives in a separate private repository.

## Protocol

[`packages/protocol/GATEWAY.md`](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md)
defines the wire format, pairing links, channel lifecycle, roles, and local
management API. Update that specification before changing the protocol.
[Build from source](../development/setup.md) explains how to exercise a
host and a viewer using isolated test data.
