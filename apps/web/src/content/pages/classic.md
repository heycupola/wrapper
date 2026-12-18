---
title: "Wrapper Classic"
description: "The deprecated account-based Wrapper CLI. Find the original v0.2.4 downloads, source, documentation and migration guide."
---

Wrapper Classic is the **deprecated** account-based version of Wrapper.
Its last release is **v0.2.4**. The original files are still available.
Remote sharing depends on the old sign-in service and relay, which may
no longer be available. Classic cannot pair with the new mobile viewers.

## Keep your current setup

Run `wrapper --help`. If you see `auth`, you have Classic. If you see
`pair`, you have the local-first CLI. The two versions use the same
command name. [Try the new CLI alongside Classic](https://docs.wrapper.sh/guides/classic.html#try-the-local-first-cli-next-to-classic)
without replacing your installation.

## Classic downloads

These are the original archives, **not** the direct-pairing CLI.
Verify your download against the [v0.2.4 checksums](https://github.com/heycupola/wrapper/releases/download/v0.2.4/checksums.txt)
and keep the included PTY helper with the executable.

- macOS: [Apple silicon](https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-darwin-arm64.tar.gz) · [Intel](https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-darwin-x86_64.tar.gz)
- Linux: [x64](https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-linux-x86_64.tar.gz) · [ARM64](https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-linux-arm64.tar.gz)

[Release notes](https://github.com/heycupola/wrapper/releases/tag/v0.2.4) ·
[Original docs](https://github.com/heycupola/wrapper/tree/v0.2.4/apps/docs) ·
[Source](https://github.com/heycupola/wrapper/tree/v0.2.4) ·
[MIT license](https://github.com/heycupola/wrapper/blob/v0.2.4/LICENSE)

## Move to direct pairing

Finish any running Classic sessions, keep your configuration, then
[follow the migration guide](https://docs.wrapper.sh/guides/classic.html#switch-from-classic).
Your account and relay codes do not transfer. Pair each device again.
