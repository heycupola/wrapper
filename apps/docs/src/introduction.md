<!-- title: Run Claude Code or Codex and rejoin from any device -->
<!-- description: Start Claude Code, Codex, or any terminal program on your computer, then answer its next prompt from your phone or laptop. Set up your first Wrapper session. -->

# Your first Wrapper session

Start Claude Code, Codex, or any terminal program on your computer. Answer
its next prompt from a phone or laptop. Your computer is the **host**:
it runs every command. You don't need a Wrapper account.

## Quick start

[Install the CLI](guides/installation.md) on macOS, Linux, or
[Windows with WSL 2](guides/windows.md). You'll need v0.3.0 or later.
If your copy asks you to sign in, [switch from Classic](guides/classic.md).

**On the host**, open your project directory and start a shared shell:

```bash
wrapper share
```

On the same Wi-Fi or a VPN, press Enter to decline the optional Cloudflare
tunnel. On first use, Wrapper waits for you to pair an **owner** device
before the shell starts. Keep the QR code and link private.

## Join from your device

- [iPhone or iPad](guides/mobile-viewer.md) — scan the QR code in the viewer,
  check the computer name and code, then open the shared session.
- [Another computer](guides/remote-share.md#pair-another-computer) — install
  the CLI there too. Run `wrapper remote add - --name work` and paste the
  private link at the prompt. Then run `wrapper attach --remote work`.

At the shell prompt, type `pwd` on either device. Both screens show the
project directory on the host. Now start your [coding agent](guides/ai-coding.md)
or any other program in that shell.

A coding agent needs no Wrapper plugin. Wrapper shares the terminal the
agent already runs in, so a paired device can follow the run and answer
its prompts.

Only have one computer? [Try two terminal windows](guides/local-attach.md)
without pairing or sharing anything.

## What you share

**Pairing** lets a device return to this host without a new code. **Sharing**
makes a session visible to every paired device. Owners can type in all
shared sessions.

To add another of your devices, run `wrapper pair` in a separate, private
terminal on the host. For someone else's device, [pair a view-only
guest](guides/devices.md) instead.

## Leave the session running

For each shortcut, press <kbd>Ctrl</kbd> + <kbd>&#92;</kbd>, release both
keys, then press the lowercase letter.

- **Leave a viewer:** close the phone view or press <kbd>d</kbd> in an
  attached terminal. The host keeps running.
- **Stop sharing:** press <kbd>u</kbd> in the original host terminal.
  Remote viewers disconnect. Press <kbd>s</kbd> after the prefix to share again.

To **end the session**, type `exit` at the shell prompt. This ends it for
everyone, even if you type it from your phone.

## How a device reaches your computer

Keep the host awake and its terminal open. For a long run over SSH, use
[tmux on a Linux server](guides/linux-remote.md). To reconnect away from
Wi-Fi, set up a [private network or temporary tunnel](reference/transports.md)
before you leave. Wrapper encrypts terminal traffic end to end between your
device and the host. There is no Wrapper-operated relay.

## What it costs

The CLI, including sharing and attaching from another computer, is free for
personal and unmodified internal use, including at work. The
[Wrapper Source License 1.0](https://wrapper.sh/license/) restricts commercial
modifications, resale, and charging for access. Run `wrapper license` for
the full terms.

The [iPhone and iPad viewer](guides/mobile-viewer.md#availability) is separate.
The TestFlight beta is free. The App Store version will require a yearly
subscription.

## Next steps

- [Review an agent's proposed edit from your phone](guides/ai-coding.md#review-an-edit-on-another-device).
- [Let someone watch without giving them a keyboard](guides/devices.md#let-someone-watch).
- [Look up a command or shortcut](reference/cli.md).
- [Find out why a device can't connect](troubleshooting.md#a-device-cannot-connect).
