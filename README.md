<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./apps/docs/src/images/mark-on-dark.svg">
    <img alt="Wrapper" src="./apps/docs/src/images/mark-on-light.svg" width="48" height="48">
  </picture>
</p>

<h1 align="center">Wrapper</h1>

<p align="center">
  Follow a coding agent or any terminal session from your phone.<br>
  Your computer runs the commands. No Wrapper account or hosted relay.
</p>

<p align="center">
  <a href="https://docs.wrapper.sh">Docs</a> ·
  <a href="https://wrapper.sh">Website</a> ·
  <a href="./LICENSE">Source license</a> ·
  <a href="./apps/docs/src/guides/classic.md">Wrapper Classic</a>
</p>

Wrapper runs your shell, or one command, in a terminal session on your machine.
Other terminals on the same machine can attach to it. When you share it, devices
you have paired can open it too: another computer running `wrapper`, or the
[iOS viewer](#ios-viewer).

A coding agent needs no Wrapper plugin. Wrapper shares the terminal the agent
already runs in, so a paired device can follow the run and answer its prompts.

- **Your real shell.** Prompt, plugins, history, files, and credentials stay on
  your computer.
- **One binary.** macOS and Linux, arm64 and x86_64. Windows runs the Linux
  binary inside [WSL 2](./apps/docs/src/guides/windows.md).
- **No account.** Pairing with a QR code or link replaces login. The maintainers
  run no server, and Wrapper collects no telemetry.
- **Encrypted end to end.** Devices talk to your computer over a Noise-encrypted
  channel, so the network in between sees only ciphertext.

## Install

On macOS or Linux:

```bash
curl -fsSL https://wrapper.sh/install | bash
```

Or with Homebrew:

```bash
brew install heycupola/tap/wrapper
```

On Windows, run `irm https://wrapper.sh/install.ps1 | iex` in PowerShell. It
installs Wrapper inside [WSL 2](./apps/docs/src/guides/windows.md).

To build from source instead, run this from a checkout with Rust 1.89+:

```bash
cargo install --locked --path apps/cli
```

See [Installation](./apps/docs/src/guides/installation.md) for release
archives, standalone APT and DNF packages, and installer requirements.

**Wrapper Classic is deprecated.** The [v0.2.4 release](https://github.com/heycupola/wrapper/releases/tag/v0.2.4),
[source](https://github.com/heycupola/wrapper/tree/v0.2.4) and
[original docs](https://github.com/heycupola/wrapper/tree/v0.2.4/apps/docs)
are still available. In the Homebrew tap, Classic is now
`heycupola/tap/wrapper@0.2`. It uses sign-in rather than QR pairing.
[Try both without replacing Classic](./apps/docs/src/guides/classic.md).

## Use

Start a coding session with `wrapper share -- claude` or `wrapper share -- codex`.
Open it on a paired device to review changes and answer prompts. Wrapper
shares the terminal; it doesn't require an integration with the tool.
See [AI coding from your phone](./apps/docs/src/guides/ai-coding.md).

```bash
wrapper share            # start your shell in a shared session
wrapper attach           # from another terminal on the same machine
wrapper pair             # pair another device (QR code and link)
wrapper run -- htop      # one command, not shared
```

In a running session, hold Control and press backslash (`\`). Release both,
then press `s` to share, `u` to unshare, `w` to toggle guest typing, or `?`
for status. Start each shortcut with `Ctrl+\`.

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

The native viewer for iPhone and iPad is a separate app.
[Open TestFlight](https://testflight.apple.com/join/EcExtPqx) and check for
**0.2.0 or later**. The earlier sign-in build cannot pair by QR. The beta is
free; in the App Store the viewer will be a yearly subscription.
See [Mobile viewer](./apps/docs/src/guides/mobile-viewer.md) for requirements.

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
| [`apps/web`](./apps/web/README.md) | Static website for wrapper.sh (Astro: `make -C apps/web build`) |
| `apps/docs`         | Documentation (mdBook: `mdbook build apps/docs`)             |

More reading:

- [Documentation](https://docs.wrapper.sh) (source in [`apps/docs/src`](./apps/docs/src))
- [CLI reference](https://docs.wrapper.sh/reference/cli.html)
- [Brand](./packages/brand/BRAND.md)
- [Environments](./ENVIRONMENTS.md) and [operations](./OPERATIONS.md)

## License and security

The local-first CLI is source-available under the
[Wrapper Source License 1.0](./LICENSE) © 2026 Cupola Labs, LLC. Run
`wrapper license` for the full text. Personal use and unmodified internal
use at work are free. Modifications and free redistribution are allowed for
noncommercial purposes under the license. Selling Wrapper, charging for
access (including subscriptions or hosting), or using a modified version
commercially requires separate written permission from Cupola Labs, LLC.
Contact [support@wrapper.sh](mailto:support@wrapper.sh) for licensing.

This is not an OSI open source license. [Classic's MIT license](https://github.com/heycupola/wrapper/blob/v0.2.4/LICENSE)
and existing grants for MIT material remain intact. Third-party assets
retain their own terms. The private iOS viewer is separate.

Report security issues privately as described in [`SECURITY.md`](./SECURITY.md).
