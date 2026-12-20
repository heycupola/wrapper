# Wrapper CLI

One Rust executable runs the host, gateway and remote viewer. macOS and
Linux, arm64 and x86_64. From the workspace root:

```sh
cargo build --locked --release -p wrapper
target/release/wrapper --help
WRAPPER_ENV=development target/release/wrapper run -- /bin/sh
```

`run` keeps the PTY on this computer. `share` also starts a gateway for
paired devices. On first interactive use, it asks about the optional Cloudflare
tunnel, then displays a one-use pairing code if no device is paired. Direct LAN
and VPN connections need no extra software. There is no Wrapper account.

- [CLI commands and keys](../docs/src/reference/cli.md)
- [Pairing, guest access and revocation](../docs/src/guides/remote-share.md)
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
