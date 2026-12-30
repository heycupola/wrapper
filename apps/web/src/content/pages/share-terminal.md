---
title: "Share a live terminal session"
description: "Let another person or device join a live terminal session on macOS, Linux or WSL 2. Watch-only guests, end-to-end encryption and no account."
updated: 2026-12-30
guide: true
---

To share a terminal, run `wrapper share` and pair the other device with a QR
code or private link. It joins the shell you are using, with the same
directory, output and running programs. You choose if it can type.

## Share with your own laptop or phone

On the computer that runs the shell:

```bash
wrapper share
```

On another computer with the [Wrapper CLI](/#install), paste the private link
when asked:

```bash
wrapper remote add - --name work
wrapper attach --remote work
```

On an iPhone or iPad, scan the QR code with the [viewer app](/#viewer).
Your own devices can type right away. Press `Ctrl` and `\` together, release
both, then press `d` to leave an attached terminal. The shell keeps running.

## Let a guest watch

Pair a teammate as a viewer before you share:

```bash
wrapper pair --view-only
wrapper share
```

They see the session and cannot type. To let guests type in it, press `Ctrl`
and `\`, release both, then press `w`. Do it again to turn typing off. Press `u`
instead of `w` to stop sharing.

Three things to know before you invite someone:

- **A pairing lasts until you revoke it.** `wrapper devices` lists every
  device, and `wrapper devices revoke <device-id>` removes one.
- **Every paired device can open every session you share.** Sessions you have
  not shared stay private.
- **A new viewer can see recent output** from before you shared. Start a new
  session if the old one showed something private.

## Share one program

Put the program after `--`. The session ends when the program exits:

```bash
wrapper share -- npm run dev
wrapper share -- vim notes.md
```

This also works for a coding agent:
[Claude Code](/claude-code-from-phone/) and [Codex](/codex-from-phone/) have
their own guides.

## Two terminals on one computer

You do not need a network or a second device to try it. Run
`wrapper run -- sh` in one window and `wrapper attach` in another. Both
control the same shell.

## How the connection works

Devices connect to your computer over the local network, a VPN such as
Tailscale or an optional Cloudflare quick tunnel. Wrapper has no accounts, and
the terminal never passes through a server of ours. Terminal traffic is
end-to-end encrypted on every path, and a
device proves itself with a credential it received when you paired it. Read
[security and privacy](https://docs.wrapper.sh/configuration/security.html)
for what each side can see.

tmux over SSH is a good choice when everyone already has an account on the
machine. The [comparison](/compare/) shows where each fits.
