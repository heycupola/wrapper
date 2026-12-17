# Installation

Wrapper is a single binary. It needs nothing else to run: no runtime, no helper
program, no service.

## Requirements

- macOS or Linux, on arm64 or x86_64
- `zsh`, `bash`, or `fish` for the optional shell integration
- Optional, only for remote access away from your network: Tailscale (or
  another private network) or `cloudflared` for a quick tunnel

## Install script

```bash
curl -fsSL https://wrapper.sh/install | bash
```

The script:

1. Detects your system: `darwin-arm64`, `darwin-x86_64`, `linux-arm64`, or
   `linux-x86_64`.
2. Downloads that release archive and `checksums.txt` from
   [GitHub Releases](https://github.com/heycupola/wrapper/releases).
3. Checks the archive's SHA-256 and stops if it does not match.
4. Installs `wrapper` into `~/.wrapper/bin`.
5. Adds `~/.wrapper/bin` to `PATH` in your shell profile if it is not there yet.

`https://wrapper.sh/install.sh` serves the same script. To read it before you
run it:

```bash
curl -fsSL https://wrapper.sh/install.sh -o install.sh
less install.sh
bash install.sh
```

Installer settings:

| Variable               | Meaning                          | Default             |
| ---------------------- | -------------------------------- | ------------------- |
| `WRAPPER_INSTALL_DIR`  | Custom prefix (manage `PATH` yourself) | `~/.wrapper`  |
| `WRAPPER_VERSION`      | Release tag, such as `v0.3.0`    | `latest`            |
| `WRAPPER_RELEASE_REPO` | GitHub repository to download from | `heycupola/wrapper` |

```bash
curl -fsSL https://wrapper.sh/install | WRAPPER_VERSION=v0.3.0 bash
```

Open a new terminal, then check:

```bash
wrapper --version
```

## Homebrew

Once the release is in the tap, install or update the same binary with:

```bash
brew install heycupola/tap/wrapper
brew upgrade heycupola/tap/wrapper
```

Use `command -v wrapper` if a previous curl install shadows Homebrew.

## Build from source

You need Rust 1.89 or newer.

```bash
git clone https://github.com/heycupola/wrapper.git
cd wrapper
cargo build --release --locked -p wrapper
./target/release/wrapper --version
```

Copy `target/release/wrapper` to any directory on your `PATH`. See
[Build from source](../development/setup.md) for tests and checks.

## First session

```bash
wrapper share
```

This starts your shell in a session that is shared with paired devices. It does
not change your shell config. The first time in an interactive terminal, Wrapper:

1. asks once whether to allow the optional Cloudflare quick tunnel, and saves
   your answer;
2. shows a pairing QR code if no device is paired yet.

In CI or a pipe there is no prompt, download or automatic pairing window.
Run `wrapper pair` in a second terminal if needed.

If you only want a local session, run a command without sharing it:

```bash
wrapper run -- htop
```

Attach from another terminal on the same computer:

```bash
wrapper attach
```

Next: [Local attach](local-attach.md) and [Remote share](remote-share.md).

## Optional: wrap every new terminal

`wrapper install` adds one line to your shell config so that every new
interactive shell runs inside Wrapper. Sharing does not need it.

```bash
wrapper install --dry-run   # show the change
wrapper install             # apply it
wrapper install --shell=zsh,bash
wrapper uninstall           # remove it
```

Skip wrapping in one terminal with `WRAPPER_DISABLE=1`.

## Update

Run the install script again. It replaces the binary in place. Running sessions
keep the old version until they exit.

## Uninstall

```bash
wrapper uninstall          # only if you ran wrapper install
rm -rf ~/.wrapper
```

Then remove the `~/.wrapper/bin` line from your shell profile. To also delete
sessions, logs, settings, the gateway key, and the list of paired devices:

```bash
rm -rf ~/.local/state/wrapper ~/.config/wrapper
```

If you set `XDG_STATE_HOME` or `XDG_CONFIG_HOME`, use those directories instead.

## Upgrading from 0.2

Version 0.2 used accounts and a hosted relay. These commands no longer exist:
`wrapper auth`, `wrapper telemetry`, `wrapper attach --relay`, and `--code`.
Pair your devices again with [`wrapper pair`](remote-share.md#pair-a-device).
Wrapper no longer reads `~/.config/wrapper/auth.json`, so you can delete it.

If `wrapper --version` still shows an old version, another copy may be earlier
on your `PATH`, for example one installed with Homebrew. Check with
`which -a wrapper` and remove the copy you do not want.
