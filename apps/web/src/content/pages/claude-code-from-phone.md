---
title: "Use Claude Code from your phone"
description: "Run Claude Code on your computer and answer its prompts from an iPhone or iPad. One command, one QR code, and the same live terminal on both screens."
updated: 2026-12-30
guide: true
---

Start Claude Code with `wrapper share -- claude` on your computer, scan the
QR code with the Wrapper viewer on your iPhone or iPad, and the same terminal
opens on your phone. Claude Code keeps running on the computer, with your
files, tools and sign-in. The phone shows the screen and sends what you type.

![Illustration of a shared session: an edit prompt on a laptop, and the same prompt on a paired iPhone](/guides/claude-code.webp){width=1224 height=858}

## What you need

- A Mac, a Linux machine or [Windows with WSL 2](https://docs.wrapper.sh/guides/windows.html), with Claude Code installed and signed in.
- The [Wrapper CLI](/#install). It is free for personal and internal use.
- The [viewer app](/#viewer) on an iPhone or iPad with iOS 18 or later. [viewerCost]

There is no Android app. You can also use [another computer](https://docs.wrapper.sh/guides/remote-share.html) instead of a phone.

## Set it up

1. Install the CLI on the computer with your project.

   ```bash
   curl -fsSL https://wrapper.sh/install | bash
   ```

2. In the project directory, start Claude Code inside Wrapper.

   ```bash
   wrapper share -- claude
   ```

3. Press Enter to decline the optional tunnel if the phone is on the same
   Wi-Fi. Scan the QR code in the viewer, check that the code matches the one
   on the computer, and confirm.

You pair once. Next time, run the same command and open the computer in the
viewer.

## Approve an edit from the phone

When Claude Code asks for permission, the prompt appears on both screens.
Read the proposed change, then answer with the same keys you would use at
your desk. The viewer has a row with Escape, Control, Tab and the arrow keys
above the keyboard. Claude Code gets ordinary terminal input, so slash
commands and menus work as they do on the computer.

If a diff is hard to read at phone width, open the session on a wider screen
before you approve it. The terminal fits the smallest screen attached.

## Use it away from home

The phone needs a way to reach the computer. Pick one before you leave:

- **Tailscale or another VPN** suits regular use. Install it on both devices.
- **A Cloudflare quick tunnel** suits a short trip. Run `wrapper remote on`.
  The address is temporary, and a restart can change it.

Both carry the same end-to-end encrypted traffic. See
[networks and tunnels](https://docs.wrapper.sh/reference/transports.html).

Keep the computer awake. If you want to close your laptop, run Claude Code on
a [Linux server or VPS](https://docs.wrapper.sh/guides/linux-remote.html)
and share it from there.

## Should you use Remote Control instead?

Claude Code has its own feature for this, called
[Remote Control](https://code.claude.com/docs/en/remote-control). It works
with the Claude app on iOS and Android and in a browser, needs no network
setup and can send push notifications. If you only use Claude Code with a
claude.ai subscription, try it first.

Wrapper is the better fit when you:

- use Claude Code with an API key, Amazon Bedrock or an LLM gateway, which
  Remote Control does not support
- want the real terminal on your phone, including the shell around Claude Code
- also run Codex, tests, builds or anything else in a terminal
- want the session end-to-end encrypted between your devices. Remote Control
  stores the transcript on Anthropic's servers while it is connected

The [full comparison](/compare/) also covers Codex and plain SSH.

## Common questions

### Can I open a Claude Code session that is already running?

Only if it was started inside Wrapper. Use `wrapper run -- claude` for
private work, then press `Ctrl` and `\` together, release both, and press `s`
to share it. For a session started without Wrapper, exit it and run
`wrapper share -- claude --continue` in the same directory. That reopens the
latest conversation there.

### Does Wrapper notify me when Claude Code needs an answer?

Yes, from v0.6.0 on the computer and version 0.4.0 of the app. Run
`wrapper setup claude` once on the computer and turn on **Notifications** in
the app's settings. The phone then hears when Claude Code asks for permission
or has waited a while for you.
[The guide](https://docs.wrapper.sh/guides/ai-coding.html#get-a-notification-on-your-phone)
has the steps and what the notification contains.

### What happens if I close the viewer?

Claude Code keeps running on the computer. Open the viewer again to return.

### Can someone else watch?

Yes. Run `wrapper pair --view-only` to pair a guest who can watch but not type.

Wrapper is not affiliated with Anthropic.
