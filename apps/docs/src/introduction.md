# Wrapper

Wrapper lets you follow an AI coding agent and answer its prompts from your
phone. Your code and tools stay on your computer. It works with any terminal
command, from an editor to a test runner.

## Quick start

[Install the CLI](guides/installation.md) on macOS, Linux or
[Windows with WSL 2](guides/windows.md). In your project directory, share your
shell:

```bash
wrapper share
```

The first time, choose whether to allow an optional tunnel. If no device
is paired, scan the QR code with the [mobile viewer](guides/mobile-viewer.md)
and check the matching code. You don't need a Wrapper account.

A coding agent needs no Wrapper plugin. Wrapper shares the terminal the
agent already runs in, so a paired device can follow the run and answer
its prompts.

Start Claude Code, Codex or another tool in that shell. To share only the
agent instead, start a new session with `wrapper share -- claude`.
[Learn how to approve changes remotely](guides/ai-coding.md).

Does your CLI ask you to sign in? See [Wrapper Classic](guides/classic.md)
for the deprecated v0.2.4 release.

## What you get

- **Your real shell.** Your prompt, plugins, history, files, and credentials
  stay on your computer. Commands typed from anywhere run there.
- **Local attach.** Run `wrapper attach` in a second terminal on the same
  computer. Traffic stays on `127.0.0.1`.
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

The local-first CLI is source-available under the
[Wrapper Source License 1.0](https://wrapper.sh/license/), copyright Cupola
Labs, LLC. In short:

- Free for personal use, and for unmodified internal use, including at work.
- You may modify it for noncommercial use only.
- You may not sell it, offer it as a paid hosted service or subscription, or
  use modified copies commercially.

The license text decides. Sharing and connecting from another computer need no
subscription. [Wrapper Classic](guides/classic.md), v0.2.4 and earlier, stays
under MIT. The [iOS viewer](guides/mobile-viewer.md) is a separate app
with its own terms. In the App Store it will be a yearly subscription; the
TestFlight beta is free.

## Platforms

| Part            | Status                                                                 |
| --------------- | ---------------------------------------------------------------------- |
| `wrapper` CLI   | macOS, Linux and Windows via WSL 2 on arm64 and x86_64. |
| Mobile viewer   | [iPhone and iPad, through TestFlight](guides/mobile-viewer.md). Only direct-pairing builds work. |
| Another computer | Any computer with `wrapper` can pair and attach.                      |

## Next steps

- [Installation](guides/installation.md)
- [AI coding from your phone](guides/ai-coding.md)
- [Local attach](guides/local-attach.md)
- [Remote share](guides/remote-share.md)
- [Security and privacy](configuration/security.md)
