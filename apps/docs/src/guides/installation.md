# Installation

Wrapper is a single binary. It needs nothing else to run: no runtime, no helper
program, no service.

## Install options

These instructions cover the local-first CLI. Its releases start at
**v0.3.0**. Release **v0.2.4** and earlier are
[Wrapper Classic](classic.md), the older account-based CLI.

| Method                                                   | For                                      |
| -------------------------------------------------------- | ---------------------------------------- |
| [Install script](#install-script)                        | macOS and Linux                          |
| [Homebrew](#homebrew)                                    | macOS and Linux                          |
| [DEB or RPM](#linux-packages)                            | Debian, Ubuntu, Fedora and RHEL          |
| [Archive](#manual-installation)                          | macOS and Linux, installed by hand       |
| [Build from source](#build-from-source)                  | macOS and Linux, with Rust 1.89 or newer |
| [PowerShell for WSL](windows.md#install-from-powershell) | Windows, into a WSL 2 distribution       |

Classic and the local-first CLI use the same command name. `wrapper --help`
tells them apart: see [Identify Classic](classic.md#identify-classic). The
install script and Homebrew replace a Classic copy that was installed the same
way. To keep Classic while you test, see
[Try the local-first CLI next to Classic](classic.md#try-the-local-first-cli-next-to-classic).

## Requirements

- macOS or Linux on arm64 or x86_64. Linux releases need glibc 2.34 or newer.
- On Windows, install inside [WSL 2](windows.md). There is no native Windows executable.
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

For macOS and Linux. Install or update the local-first CLI with:

```bash
brew install heycupola/tap/wrapper
brew upgrade heycupola/tap/wrapper
```

Use `command -v wrapper` if a previous curl install shadows Homebrew. Classic
v0.2.4 is the separate formula `heycupola/tap/wrapper@0.2`: see
[Stay on Classic](classic.md#stay-on-classic).

## Manual installation

Download **one** `.tar.gz` archive and `checksums.txt` from the same
[release](https://github.com/heycupola/wrapper/releases/latest), v0.3.0 or
later. Archives attached to v0.2.4 and earlier are Classic, with
the same file names; these steps do not apply to them. Apple silicon uses `darwin-arm64`, Intel Macs use `darwin-x86_64`. On Linux,
`uname -m` reports `aarch64` for `linux-arm64` or `x86_64` for `linux-x86_64`.

In a new directory containing just those two files, substitute the name of
your archive below. Stop if the checksum fails or the file is missing.

```bash
file=wrapper-darwin-arm64.tar.gz
awk -v file="$file" '$2 == file' checksums.txt | shasum -a 256 -c -
```

On Linux you can use `sha256sum -c -` in place of `shasum -a 256 -c -`.
After a successful check:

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

The `.deb` and `.rpm` are standalone packages, not a repository. They install
`/usr/bin/wrapper`. Download one from a
[release](https://github.com/heycupola/wrapper/releases/latest), or
[build them locally](#build-packages-locally). Use a new download directory
for each release and verify
the package against `linux-packages-checksums.txt` **from the same release**.
The examples use `x86_64`; substitute `arm64` on ARM.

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

You need Rust 1.89 or newer and a C compiler (Xcode Command Line Tools on
macOS, `build-essential` on Debian and Ubuntu). Use a checkout with the Rust
workspace (`Cargo.toml` at the root and `apps/cli/Cargo.toml`); Classic
releases cannot be built this way. From that directory:

```bash
cargo install --locked --path apps/cli
wrapper --version
```

Cargo places the CLI in `~/.cargo/bin` by default. If Classic is installed,
this adds a second `wrapper` to your `PATH`; to test without that, see
[Wrapper Classic](classic.md#try-the-local-first-cli-next-to-classic). To
build without installing, see [Build from source](../development/setup.md).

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

Next: [AI coding from your phone](ai-coding.md), [Local attach](local-attach.md)
and [Remote share](remote-share.md).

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

Use the same installation method. Rerun the script, upgrade the formula,
or install the newer package file. Running sessions keep the old version
until they exit.

## Uninstall

If you ran `wrapper install`, first run `wrapper uninstall` to remove the
shell integration. Then remove the CLI using the method you installed it with:

- Homebrew: `brew uninstall heycupola/tap/wrapper`
- APT: `sudo apt remove wrapper`
- DNF: `sudo dnf remove wrapper`
- Cargo: `cargo uninstall wrapper`
- Manual archive: remove `~/.local/bin/wrapper`
- Install script: remove `~/.wrapper/bin/wrapper` and the `~/.wrapper/bin`
  profile line only if you do not use that installation for Classic.

**Keep your data if you may return to [Classic](classic.md#your-classic-data).**
Both versions use the same directories. The following optional command also
removes Classic's sign-in and session files, all local logs and settings,
the gateway key, and every paired device:

```bash
rm -rf ~/.local/state/wrapper ~/.config/wrapper
```

If you set `XDG_STATE_HOME` or `XDG_CONFIG_HOME`, use those directories instead.

## Upgrading from 0.2

Version 0.2 is now [Wrapper Classic](classic.md). It used accounts and a hosted
relay. These commands do not exist in the local-first CLI:
`wrapper auth`, `wrapper telemetry`, `wrapper attach --relay`, and `--code`.
Pair your devices again with [`wrapper pair`](remote-share.md#pair-a-device).
The local-first CLI ignores `~/.config/wrapper/auth.json` and deletes nothing.
See [Switch from Classic](classic.md#switch-from-classic).

If `wrapper --version` still shows an old version, another copy may be earlier
on your `PATH`, for example one installed with Homebrew. Check with
`which -a wrapper` and remove the copy you do not want.
