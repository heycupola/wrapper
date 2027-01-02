<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./apps/docs/src/images/mark-on-dark.svg">
    <img alt="Wrapper" src="./apps/docs/src/images/mark-on-light.svg" width="48" height="48">
  </picture>
</p>

<h1 align="center">Wrapper</h1>

<p align="center">
  Start Claude Code, Codex, or any terminal program on your computer.<br>
  Rejoin the same live session from a laptop, iPhone, or iPad.
</p>

<p align="center">
  <a href="https://docs.wrapper.sh">Quick start</a> ·
  <a href="https://docs.wrapper.sh/reference/cli.html">CLI reference</a> ·
  <a href="https://wrapper.sh">Website</a> ·
  <a href="https://wrapper.sh/guides/">Guides</a> ·
  <a href="./LICENSE">Source license</a>
</p>

Wrapper runs a shell or one command on the computer with your project.
A second terminal on that computer, a paired laptop, or the iOS viewer can
join the same live session. Every keystroke goes to that program. The working
directory, files, credentials, and processes stay on the host.

A coding agent needs no Wrapper plugin. Wrapper shares the terminal the agent
already runs in, so a paired device can follow the run and answer its prompts.
See how that [compares](https://wrapper.sh/compare/) with Claude Code Remote
Control, Codex in the ChatGPT app, T3 Code, and SSH or Mosh with tmux.

Wrapper is one Rust binary. Pair a device with a QR code or private link.
There is no Wrapper account and no telemetry. Terminal traffic between a
paired device and the host is encrypted end to end and never passes through a
server of ours.

## Install

On macOS or Linux (arm64 or x86_64):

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
`wrapper --help` lists `pair`, `devices`, `setup`, and `gateway`.

## Use

**On the host**, start a shared shell in your project directory:

```bash
wrapper share
```

For a LAN or VPN connection, decline the optional tunnel. If nothing is
paired yet, the host waits for your first device. Scan the QR code in the
[iOS viewer](#ios-viewer), or follow the laptop steps below. For an
additional device, run `wrapper pair` in a separate, private host terminal.

**On another computer** with Wrapper installed, name the host `work`:

```bash
wrapper remote add - --name work
```

Paste the private link at the prompt. Once pairing succeeds, open the
session with this command. Use the same command each time you return:

```bash
wrapper attach --remote work
```

Press `Ctrl+\`, release both keys, then press `d` in the attached terminal
to detach. On the host, use the same prefix followed by `u` to stop
sharing or `s` to share again. Exiting the shell ends the session for everyone.

- **One program:** `wrapper share -- claude` or `wrapper share -- codex`
  ends the session when the [agent](./apps/docs/src/guides/ai-coding.md) exits.
- **A waiting agent:** `wrapper waiting` lists the [agents](./apps/docs/src/guides/ai-coding.md#see-which-agent-waits)
  that need you, on all your computers. So does the iPhone and iPad app from
  version 0.5.0. A phone can get a
  [notification](./apps/docs/src/guides/ai-coding.md#get-a-notification-on-your-phone)
  that only it can read.
- **One computer:** `wrapper run -- sh` starts a local shell. Run
  `wrapper attach` in a [second terminal](./apps/docs/src/guides/local-attach.md).
- **A guest:** use [`wrapper pair --view-only`](./apps/docs/src/guides/devices.md)
  before sharing. Every paired device sees every shared session. Owners
  can type; `Ctrl+\` then `w` toggles guest typing for one session.

## How devices reach your computer

Use the same LAN, a private network such as Tailscale, or an optional
Cloudflare quick tunnel. The tunnel address is temporary. Cloudflare sees
connection metadata but not terminal content. [Set up your computer or a VPS](./apps/docs/src/guides/away-from-home.md)
before you leave your network.

Keep the host awake and its terminal open. To keep a job running after an
SSH logout, [start it inside tmux on a Linux server](./apps/docs/src/guides/linux-remote.md).

## iOS viewer

The native viewer for iPhone and iPad is a separate app and needs iOS 18
or later. [Get it on the App Store](https://apps.apple.com/app/id6803500891). It needs a
subscription, **$19.99 a year** in the US until you cancel.
See [Pair an iPhone or iPad](./apps/docs/src/guides/mobile-viewer.md).

## Build from source

Requires Rust 1.89 or newer.

```bash
cargo build --release --locked -p wrapper    # target/release/wrapper
cargo test --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Use `WRAPPER_ENV=development` for each test command. It selects separate
`wrapper-dev` state and config directories and defaults to gateway port `9728`.
See [Build from source](./apps/docs/src/development/setup.md) for a local
two-terminal check.

## Repository

| Path                | Contents                                                     |
| ------------------- | ------------------------------------------------------------ |
| `apps/cli`          | The `wrapper` binary                                         |
| `packages/terminal` | Native session host and PTY                                  |
| `packages/gateway`  | Gateway for paired devices: pairing, devices, optional tunnel |
| `packages/protocol` | Wire format; the spec is [`GATEWAY.md`](./packages/protocol/GATEWAY.md) |
| `packages/state`    | Private, atomically written per-user files                   |
| `packages/email`    | Email templates; `bun run preview` there writes each one to a file |
| `tools/xtask`       | Release packaging, site checks and brand asset generation    |
| [`apps/web`](./apps/web/README.md) | Static website for wrapper.sh (Astro: `make -C apps/web build`) |
| `apps/docs`         | Documentation (mdBook: `mdbook build apps/docs`)             |

More reading:

- [Documentation](https://docs.wrapper.sh) (source in [`apps/docs/src`](./apps/docs/src))
- [Troubleshooting](./apps/docs/src/troubleshooting.md) and [security and privacy](./apps/docs/src/configuration/security.md)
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

This is not an OSI open source license. Third-party assets retain their own
terms. The private iOS viewer is separate.

Releases through v0.2.4 are the deprecated account-based CLI. Their MIT
grants remain intact. Current installers do not install them. See
[Migrate from Classic](./apps/docs/src/guides/classic.md) only if an existing
`wrapper` asks you to sign in.

Report security issues privately as described in [`SECURITY.md`](./SECURITY.md).
