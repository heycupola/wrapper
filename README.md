<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./apps/docs/src/images/mark-on-dark.svg">
    <img alt="Wrapper" src="./apps/docs/src/images/mark-on-light.svg" width="48" height="48">
  </picture>
</p>

<h1 align="center">Wrapper</h1>

<p align="center">
  Share a live terminal from your own computer with your own devices.<br>
  Open source. No account. No hosted service.
</p>

<p align="center">
  <a href="https://docs.wrapper.sh">Docs</a> ·
  <a href="https://wrapper.sh">Website</a> ·
  <a href="./LICENSE">MIT license</a>
</p>

Wrapper runs your shell, or one command, in a terminal session on your machine.
Other terminals on the same machine can attach to it. When you share it, devices
you have paired can open it too: another computer running `wrapper`, or the iOS
viewer.

- **Your real shell.** Prompt, plugins, history, files, and credentials stay on
  your computer.
- **One binary.** macOS and Linux, arm64 and x86_64. Nothing else to install.
- **No account.** Pairing with a QR code or link replaces login. The maintainers
  run no server, and Wrapper collects no telemetry.
- **Encrypted end to end.** Devices talk to your computer over a Noise-encrypted
  channel, so the network in between sees only ciphertext.

## Install

```bash
curl -fsSL https://wrapper.sh/install | bash
```

The script downloads the release for your platform from
[GitHub Releases](https://github.com/heycupola/wrapper/releases), checks its
SHA-256 against `checksums.txt`, and installs it into `~/.wrapper/bin`. To build
it yourself, see [Build from source](#build-from-source).

## Use

```bash
wrapper share            # start your shell in a shared session
wrapper attach           # from another terminal on the same machine
wrapper pair             # pair another device (QR code and link)
wrapper run -- htop      # one command, not shared
```

In a running session, press `Ctrl+\` and then `s` to share, `u` to unshare,
`w` to let view-only devices type, or `?` for status.

On another computer, paste the link when prompted, then attach. Reading
the link from stdin keeps it out of shell history.

```bash
wrapper remote add - --name work
wrapper attach --remote work
```

## How devices reach your computer

1. Your local network, first.
2. Tailscale or another private network you already use.
3. An optional Cloudflare quick tunnel, only after you agree. Its address is
   temporary, it can fail, and nobody guarantees it stays up. Cloudflare sees
   connection metadata but not terminal content.

There is no relay run by the maintainers. See
[Connection paths](https://docs.wrapper.sh/reference/transports.html).

## iOS viewer

The SwiftUI viewer for iPhone and iPad is in private development in a separate
repository. It is not in the App Store, its source is not public, and it is not
covered by this repository's MIT license. Until it is available, pair another
computer instead.

## Build from source

Requires Rust 1.89 or newer.

```bash
cargo build --release --locked -p wrapper    # target/release/wrapper
cargo test --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Run a development build with `WRAPPER_ENV=development`. It uses separate
`wrapper-dev` state and config directories and gateway port `9728`, so it never
touches a real installation.

## Repository

| Path                | Contents                                                     |
| ------------------- | ------------------------------------------------------------ |
| `apps/cli`          | The `wrapper` binary                                         |
| `packages/terminal` | Native session host and PTY                                  |
| `packages/gateway`  | Gateway for paired devices: pairing, devices, optional tunnel |
| `packages/protocol` | Wire format; the spec is [`GATEWAY.md`](./packages/protocol/GATEWAY.md) |
| `packages/state`    | Private, atomically written per-user files                   |
| `tools/xtask`       | Release packaging, site checks and brand asset generation    |
| [`apps/web`](./apps/web/README.md) | Static website for wrapper.sh (Zola: `make -C apps/web build`) |
| `apps/docs`         | Documentation (mdBook: `mdbook build apps/docs`)             |

More reading:

- [Documentation](https://docs.wrapper.sh) (source in [`apps/docs/src`](./apps/docs/src))
- [CLI reference](https://docs.wrapper.sh/reference/cli.html)
- [Brand](./packages/brand/BRAND.md)
- [Environments](./ENVIRONMENTS.md) and [operations](./OPERATIONS.md)

## License and security

This repository is [MIT](./LICENSE) © 2026 Cupola Labs, LLC. The iOS viewer is
not part of it and is not covered by this license.

Report security issues privately as described in [`SECURITY.md`](./SECURITY.md).
