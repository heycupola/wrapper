<!-- title: Install the Wrapper CLI on macOS, Linux, or WSL 2 -->
<!-- description: Install the Wrapper CLI with one command, Homebrew, APT, or DNF on macOS, Linux, and Windows with WSL 2. Update, verify, or remove it. -->

# Install the CLI

Install `wrapper` on the computer that runs your project. Install it on a
second computer too if you want to attach from its terminal. On iPhone or
iPad, use the [viewer app](mobile-viewer.md) instead.

Already have `wrapper`? Check `wrapper --help` first. If it lists `auth`
instead of `pair`, [read the Classic migration guide](classic.md) before
replacing your binary.

## Install options

Choose one method. They all install the same single-binary CLI.

- **Coding agent:** [paste a prompt](#with-a-coding-agent).
- **macOS or Linux:** [install script](#install-script) or [Homebrew](#homebrew).
- **Windows:** [install into WSL 2 from PowerShell](windows.md#install-from-powershell).
- **Linux packages:** [Debian or Ubuntu](#debian-and-ubuntu) ·
  [Fedora or RHEL](#fedora-and-rhel).
- **Manual:** [verified archive](#manual-installation) or
  [build from source](#build-from-source).

## Requirements

Release binaries support arm64 and x86_64. Linux, including WSL 2, needs
glibc 2.34 or newer. You don't need Rust to run a release, or a separate
service to share on your network. Only the optional
[quick tunnel](../reference/transports.md#cloudflare-quick-tunnel) needs
`cloudflared`.

## With a coding agent

Paste this into Claude Code, Codex, or another agent on the computer that
will run your sessions:

```text
Install Wrapper on this computer. Instructions: https://wrapper.sh/agent.md
```

The agent runs the [install script](#install-script), checks the version,
and tells you how to start. Pairing a device stays with you.

## Install script

In a macOS or Linux terminal, as your normal user:

```bash
curl -fsSL https://wrapper.sh/install | bash
```

The script selects your platform, downloads the archive and `checksums.txt`
from the same [GitHub release](https://github.com/heycupola/wrapper/releases/latest),
and verifies the SHA-256 checksum before installing `~/.wrapper/bin/wrapper`.
It uses `curl`, `tar`, and `sha256sum` or `shasum`.

If needed, it adds `~/.wrapper/bin` to `PATH` in the profile it prints.
Open a new terminal, then [check the installation](#first-session).
This does **not** enable automatic shell wrapping.

To inspect the same script before running it, use a new directory:

```bash
curl -fsSL https://wrapper.sh/install.sh -o wrapper-install.sh
less wrapper-install.sh
```

After review, run `bash wrapper-install.sh`. To pin a release, run
`WRAPPER_VERSION=v0.3.0 bash wrapper-install.sh` instead.

| Installer setting | Default | Effect |
| --- | --- | --- |
| `WRAPPER_VERSION` | `latest` | Select a release tag. The current installer rejects Classic releases. |
| `WRAPPER_INSTALL_DIR` | `~/.wrapper` | Install under `<dir>/bin`. If you set this, manage `PATH` yourself. |
| `WRAPPER_RELEASE_REPO` | `heycupola/wrapper` | Select the GitHub repository for both the binary and checksums. Use only a source you trust. |

## Homebrew

On macOS or Linux:

```bash
brew install heycupola/tap/wrapper
```

The unversioned formula installs the local-first CLI.
[`wrapper@0.2`](classic.md#stay-on-classic) is the deprecated Classic binary.

## First session

In a new terminal, check which binary runs:

```bash
command -v wrapper
wrapper --version
wrapper --help
```

Look for version `0.3.0` or later and the `pair`, `devices`, and `gateway`
commands. If you see a different copy, [check your `PATH`](../troubleshooting.md#wrapper---version-shows-an-old-version).

For a local check, start a shell:

```bash
wrapper run -- sh
```

Run `wrapper attach` in a second terminal to
[join that shell](local-attach.md). Type `exit` in the first terminal to
finish. To use another device, start a new session with
[`wrapper share`](../introduction.md#quick-start).

## Manual installation

Download one `.tar.gz` archive and `checksums.txt` from the same
[release](https://github.com/heycupola/wrapper/releases/latest), v0.3.0 or
later. Use a new directory. Classic archives have the same filenames but
different contents.

| Platform | Archive |
| --- | --- |
| Apple silicon | `wrapper-darwin-arm64.tar.gz` |
| Intel Mac | `wrapper-darwin-x86_64.tar.gz` |
| Linux arm64 (`aarch64`) | `wrapper-linux-arm64.tar.gz` |
| Linux x64 (`x86_64`) | `wrapper-linux-x86_64.tar.gz` |

The macOS archives aren't notarized. If Gatekeeper blocks a browser
download, use the [script](#install-script) or [Homebrew](#homebrew).

Set `file` to your archive name in Bash or Zsh and check its checksum:

```bash
file=wrapper-darwin-arm64.tar.gz
awk -v file="$file" '$2 == file' checksums.txt | shasum -a 256 -c -
```

On Linux, `sha256sum -c -` works in place of `shasum -a 256 -c -`.
Continue **only** if the named archive reports `OK`:

```bash
tar -xzf "$file" bin/wrapper
mkdir -p "$HOME/.local/bin"
install -m 755 bin/wrapper "$HOME/.local/bin/wrapper"
"$HOME/.local/bin/wrapper" --version
```

Add `~/.local/bin` to your shell's `PATH` if necessary.

The macOS archives are not notarized. macOS blocks a binary that came from an
archive a browser downloaded. Use the [install script](#install-script) or
[Homebrew](#homebrew) instead, or download the archive with `curl`.

## Linux packages

Download one package and **`linux-packages-checksums.txt`** from the same
[release](https://github.com/heycupola/wrapper/releases/latest). The archive
checksum file doesn't cover packages. Run the matching block in the download
directory, substituting `arm64` for `x86_64` on ARM.

Both packages install `/usr/bin/wrapper`. Neither adds a package repository.

### Debian and Ubuntu

```bash
pkg=wrapper-linux-x86_64.deb
awk -v file="$pkg" '$2 == file' linux-packages-checksums.txt | sha256sum -c - &&
  sudo apt install "./$pkg"
```

### Fedora and RHEL

```bash
pkg=wrapper-linux-x86_64.rpm
awk -v file="$pkg" '$2 == file' linux-packages-checksums.txt | sha256sum -c - &&
  sudo dnf install "./$pkg"
```

### Build packages locally

To make both formats for your own architecture from a trusted local-first
checkout, install `dpkg-dev` and `rpm` (package names on Ubuntu). Run on Linux:

```bash
cargo build --release --locked -p wrapper
cargo xtask package target/release/wrapper
```

The verified packages and archive are in `dist/`. The combined checksum
manifests are generated by the release job after all architectures are built.

## Build from source

With Rust 1.89 or newer and a C compiler, run this at the root of the
[Wrapper repository](https://github.com/heycupola/wrapper) containing
`Cargo.toml` and `Cargo.lock`:

```bash
cargo install --locked --path apps/cli
wrapper --version
```

Cargo installs into `~/.cargo/bin` by default. To test without changing
your installed CLI, [build a development copy](../development/setup.md).

## Optional: wrap every new terminal

`wrapper install` configures shell startup. It doesn't download the CLI.
Use this if you want new interactive Bash, Zsh, or Fish shells to start
as **local** Wrapper sessions, ready to share later with `Ctrl+\` then `s`.

Preview the managed block and the profile it will change:

```bash
wrapper install --dry-run
```

Run `wrapper install` to apply it to your current shell, or select specific
shells with `wrapper install --shell=zsh,bash`. Confirm the displayed changes
and open a new terminal. Don't run `wrapper share` inside that new session;
use the shortcut.

To skip the block, set `WRAPPER_DISABLE=1` **before** the interactive shell
starts. To remove it, run `wrapper uninstall`. See [shell integration
options](../reference/cli.md#shell-integration).

## Update

Use the original method: rerun the script, run `brew upgrade heycupola/tap/wrapper`,
install the newer package or archive, or rebuild from updated sources.
Check `command -v wrapper` and `wrapper --version` afterward.

Live sessions keep their original binary. If the CLI reports a different
gateway version, `wrapper gateway stop` disconnects remote devices without
ending the sessions. Start the gateway with the updated CLI when you're
ready to share again.

## Uninstall

Finish your sessions and run `wrapper gateway stop`. If you enabled shell
integration, run `wrapper uninstall` **before** removing the executable.
That command only removes the shell startup block.

| Installed with | Remove the CLI |
| --- | --- |
| Script | Remove `~/.wrapper/bin/wrapper` and its `PATH` entry if nothing else uses it. For a custom prefix, use that path instead. |
| Homebrew | `brew uninstall heycupola/tap/wrapper` |
| APT or DNF | `sudo apt remove wrapper` or `sudo dnf remove wrapper` |
| Archive | Remove the binary you copied, usually `~/.local/bin/wrapper`. |
| Cargo | `cargo uninstall wrapper` |

Removing the binary keeps your settings and pairings. To erase those too,
review and delete only Wrapper's [state and config directories](../configuration/environment.md#directories).
The defaults are `~/.local/state/wrapper` and `~/.config/wrapper`. Deleting
them removes the host identity, device credentials, preferences, and logs.
All devices will need to pair again. **Keep both directories if you need
[Classic data](classic.md#your-classic-data).**

## Upgrading from 0.2

Classic accounts and relay codes don't transfer. [Try the new CLI alongside
Classic](classic.md#try-the-local-first-cli-next-to-classic) or [switch and
pair your devices](classic.md#switch-from-classic).
