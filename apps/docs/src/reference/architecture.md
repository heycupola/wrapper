# Architecture

Wrapper is one Rust binary, `wrapper`. Every part of it runs on your computer
as your user. There is no hosted backend.

## Processes

```text
 your terminal                     another local terminal
      |                                     |
      | keyboard and screen, direct         | wrapper attach
      v                                     v
 +------------------------------------------------+
 | session host (wrapper shell-host)              |
 |   PTY running your shell or command            |
 |   WebSocket on 127.0.0.1, per-session token    |
 +------------------------------------------------+
      ^  registry: <state>/sessions-direct.json
      |
 +------------------------------------------------+
 | gateway (one per user, only while needed)      |
 |   HTTP + WebSocket on gateway.port (9727)      |
 |   Noise-encrypted channel per device           |
 |   local control API on 127.0.0.1               |
 +------------------------------------------------+
      ^
      | LAN, Tailscale, configured host, or optional quick tunnel
      |
 paired device: iOS or Android viewer, or wrapper on another computer
```

**Session host.** One process per session. It owns a PTY and runs your shell or
command in it. The host terminal reads and writes the PTY directly, driven by
terminal and keyboard events. Other local terminals attach through a WebSocket
on `127.0.0.1` that requires the session's token. The PTY size is the smallest
size among all connected displays. The host keeps recent output in memory so a
new viewer sees the current screen.

**Session registry.** `<state>/sessions-direct.json` lists live sessions with their
port, local token, and share flags (`shared`, `guestInput`). Writers take a
lock and replace the file atomically, so readers always see a complete file.

**Gateway.** Started on demand by `wrapper share` or `wrapper pair`. It reads
the registry and exposes only shared sessions. For each device it runs a Noise
handshake, checks the device's credential, and then forwards session frames to
and from that session's local WebSocket. It drops typing from devices that are
not allowed to type. It exits about 60 seconds after the last shared session,
pairing window, and connected device are gone.

**Local control API.** The `wrapper` command on the same computer manages the
gateway through an HTTP listener on `127.0.0.1`, authenticated with a token from
`<state>/gateway.json`. Devices never use it.

## Workspace

The repository is a Cargo workspace (edition 2024, Rust 1.89 or newer).

| Path                 | Crate              | Role                                                   |
| -------------------- | ------------------ | ------------------------------------------------------ |
| `apps/cli`           | `wrapper`          | The command-line binary                                 |
| `packages/terminal`  | `wrapper-terminal` | Native session host and PTY                             |
| `packages/gateway`   | `wrapper-gateway`  | Gateway server, pairing, devices, tunnel provider       |
| `packages/protocol`  | `wrapper-protocol` | Wire format shared by the gateway and device clients    |
| `packages/state`     | `wrapper-state`    | Private, atomically written per-user files              |
| `apps/web`           |                    | Static website for `wrapper.sh`, built with Astro       |
| `apps/docs`          |                    | This documentation, built with mdBook                   |

The gateway uses Tokio and Axum for networking and `snow` for Noise.
The SwiftUI and Kotlin viewers live in a separate private repository.

## Protocol

The device protocol is specified in
[`packages/protocol/GATEWAY.md`](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md):
transport, Noise handshake and framing, control messages, pairing links, roles,
the address list, and the local control API. Implementations change that file
first when the protocol changes.
