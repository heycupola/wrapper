---
title: "Use the Codex CLI from your phone"
description: "Follow a Codex CLI session on your Mac, Linux machine or server from an iPhone or iPad. Reply, approve commands and keep the same terminal open on both."
updated: 2026-12-30
guide: true
---

Run `wrapper share -- codex` on the computer with your project and scan the
QR code with the Wrapper viewer on your iPhone or iPad. The Codex CLI runs on
that computer, and its terminal is open on the phone too. You can read the
output, approve commands and type the next instruction from either one.

## Which Codex do you use?

OpenAI has its own remote feature, and it covers a different case. The ChatGPT
app on iOS and Android can control Codex in the **ChatGPT desktop app** on
macOS or Windows. OpenAI's guide says you
[can't set it up from the Codex CLI or IDE extension](https://learn.chatgpt.com/docs/remote-connections).

- **You use Codex in the desktop app:** use OpenAI's feature. It needs no
  network setup and sends notifications.
- **You use `codex` in a terminal:** use Wrapper. It shares the terminal, so it
  works with the CLI as it is.
- **You run Codex on a server:** both work. OpenAI's feature reaches an SSH
  host through a desktop app that has to stay open on your Mac or PC. Wrapper
  runs on the server itself.

## Set it up

Install the [Wrapper CLI](/#install) where Codex runs. macOS, Linux and
[Windows through WSL 2](https://docs.wrapper.sh/guides/windows.html) work.

```bash
curl -fsSL https://wrapper.sh/install | bash
```

Then start Codex in your project directory:

```bash
wrapper share -- codex
```

The first time, Wrapper shows a QR code before Codex starts. Scan it with the
[viewer app](/#viewer), compare the code on both screens and confirm. The
viewer needs iOS 18 or later. There is no Android app.

The CLI is free. The viewer is a separate app. [viewerCost]

To keep the shell after Codex exits, run `wrapper share` and start `codex`
at the prompt. You can then check `git diff` or run the tests from the phone.

## Run Codex on a server

A server keeps working while your laptop sleeps. Start the session inside
tmux, so it also survives the end of your SSH connection:

```bash
ssh devbox
tmux new -s work 'wrapper share -- codex'
```

Pair the phone, then detach from tmux and close the laptop. Reach the server
over Tailscale or another private network, and keep Wrapper's port closed to
the public internet. The
[Linux server guide](https://docs.wrapper.sh/guides/linux-remote.html) has the
details.

## Stay in control

- Codex still applies its own approval and sandbox settings. Anyone who can
  type in the session can answer its prompts.
- To let a teammate watch without typing, pair them with
  `wrapper pair --view-only`.
- Terminal traffic between your devices is end-to-end encrypted. Codex still
  sends prompts and code to OpenAI as it always does.

Wrapper can't tell by itself when Codex finishes or asks a question. From
v0.6.0 on, the phone gets a notification when something in the session runs
`wrapper notify --state waiting`. See
[notifications](https://docs.wrapper.sh/guides/ai-coding.html#get-a-notification-on-your-phone).

See how this [compares with other options](/compare/), or
[do the same with Claude Code](/claude-code-from-phone/).

Wrapper is not affiliated with OpenAI.
