# Wrapper

Wrapper runs your shell, or one command, inside a terminal session on your own
computer. Other terminals on the same computer can attach to that session. When
you choose to share it, devices you have paired can open it too.

Wrapper is one binary for macOS and Linux. It has no account, no login, and no
hosted backend. The maintainers run no server that your terminal goes through.

## What you get

- **Your real shell.** Your prompt, plugins, history, files, and credentials
  stay on your computer. Commands typed from anywhere run there.
- **Local attach.** Open the same live session from a second terminal on the
  same computer. Traffic stays on `127.0.0.1`.
- **Sharing with your devices.** Pair a device once by scanning a QR code or
  pasting a pairing link. A paired device can open the sessions you share, and
  nothing else.
- **You decide who types.** Owner devices can type. View-only devices watch
  until you turn guest typing on for a session.
- **No account to lose.** Pairing replaces login. Credentials live in files on
  your computer and on the paired device.

## How a device reaches your computer

Wrapper tries the simplest path first:

1. **Your local network.** Same Wi-Fi or wired network.
2. **A private network you already use,** such as Tailscale.
3. **An optional Cloudflare quick tunnel,** only if you allow it. The address is
   temporary and changes when Wrapper restarts. It can fail, and nobody
   guarantees it stays up.

Every connection between a device and your computer is end-to-end encrypted.
The network in between, including a tunnel, sees only ciphertext. See
[Connection paths](reference/transports.md) for what each path exposes.

## What it costs

Nothing. The command-line tool is open source under the MIT license. There is no
paid plan, no subscription, and no telemetry. Older releases had accounts and a
paid plan for a hosted relay. Those are gone.

## Platforms

| Part            | Status                                                                 |
| --------------- | ---------------------------------------------------------------------- |
| `wrapper` CLI   | macOS and Linux, on arm64 and x86_64. Native Windows is not supported. |
| iOS viewer      | In private development. Not in the App Store. See [Mobile viewer](guides/mobile-viewer.md). |
| Another computer | Any computer with `wrapper` can pair and attach.                      |

## Quick start

```bash
curl -fsSL https://wrapper.sh/install | bash
wrapper share
```

`wrapper share` starts your shell in a shared session. The first time, it asks
once whether to allow the optional tunnel, and it shows a pairing QR code if no
device is paired yet. From another terminal on the same computer:

```bash
wrapper attach
```

Next:

- [Installation](guides/installation.md)
- [Local attach](guides/local-attach.md)
- [Remote share](guides/remote-share.md)
- [Security and privacy](configuration/security.md)
