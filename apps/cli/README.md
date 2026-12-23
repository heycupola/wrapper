# Wrapper CLI

One Rust executable runs the host, gateway and remote viewer. macOS and
Linux, arm64 and x86_64. From the workspace root:

```sh
cargo build --locked --release -p wrapper
target/release/wrapper --help
WRAPPER_ENV=development target/release/wrapper run -- /bin/sh
```

`wrapper run -- sh` starts a local shell. A second terminal running
`wrapper attach` joins that same shell over loopback. Use the same
`WRAPPER_ENV` in both terminals.

`wrapper share` starts a shell and a gateway for paired devices. The first
interactive share asks about the optional Cloudflare tunnel. With no paired
devices, it waits for the first **owner** pairing before starting the shell.
Use `wrapper pair --view-only` in a private terminal to pair a guest instead.
Pairings persist across sessions. There is no Wrapper account.

- [Quick start](../docs/src/introduction.md) and [commands and shortcuts](../docs/src/reference/cli.md)
- [Connect another computer](../docs/src/guides/remote-share.md) or [an iPhone or iPad](../docs/src/guides/mobile-viewer.md)
- [Guest typing and revocation](../docs/src/guides/devices.md)
- [Networks and tunnels](../docs/src/reference/transports.md)
- [Paths and settings](../docs/src/configuration/environment.md)
- [Wire protocol](../../packages/protocol/GATEWAY.md)

## Verify

```sh
cargo test --workspace --locked
cargo test --release --locked -p wrapper --test workflow measure_local_session -- --ignored --nocapture
cargo xtask package target/release/wrapper
```

The workflow test uses two isolated homes and loopback. The opt-in benchmark
reports process startup, idle host RSS/CPU time and PTY line round trips. It
does not measure a phone, a WAN or a cold filesystem cache. Packaging checks
the target architecture and runs the extracted program in a disposable home.
`external_viewer_interop` is a separate opt-in test for maintainers with a
viewer build. It sends the one-time link to `WRAPPER_TEST_VIEWER` on stdin
and checks a round trip to a shell restricted to a fixed read/echo script.
