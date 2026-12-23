---
title: "Claude Code Remote Control alternatives compared"
description: "Four ways to reach a coding agent on your computer from a phone: Wrapper, Claude Code Remote Control, Codex in the ChatGPT app, and SSH with tmux."
updated: 2026-12-23
guide: true
---

All four let you follow work on your own computer from somewhere else. The
short version:

- **Claude Code Remote Control** if you only use Claude Code with a claude.ai
  subscription.
- **Codex in the ChatGPT app** if you use Codex in the ChatGPT desktop app.
- **SSH with tmux** if you want standard tools and already manage SSH keys.
- **Wrapper** if you use more than one agent, use the Codex CLI, sign in to
  Claude Code with an API key, or want a guest to watch without typing.

We make Wrapper. The facts about the others come from their own documentation,
linked below, checked on December 23, 2026.

| | Wrapper | Claude Code Remote Control | Codex in the ChatGPT app | SSH with tmux |
| --- | --- | --- | --- | --- |
| What you see | The live terminal | A Claude Code chat | A Codex chat | The live terminal |
| Works with | Any terminal program | Claude Code | Codex in the desktop app, including its SSH hosts | Any terminal program |
| Computer | macOS, Linux, Windows via WSL 2 | Where Claude Code runs | macOS, Windows | Any SSH server |
| Phone | iPhone, iPad | iOS, Android, browser | iOS, Android | Any SSH client |
| Account | None | claude.ai subscription | ChatGPT | A login on the computer |
| Traffic goes through | LAN, VPN or optional tunnel | Anthropic's API | OpenAI's relay | LAN, VPN or open port |
| Session stored by a provider | No | Yes, while connected | Not stated | No |
| Push notifications | No | Yes | Yes | No |
| Price | Free CLI, [separate viewer app](/#viewer) | Part of the subscription | Part of ChatGPT, including the Free plan | Free tools |

## Claude Code Remote Control

Run `claude remote-control`, or `/remote-control` in a session, and open it in
the Claude app or at claude.ai/code. Claude Code connects out to Anthropic's
API, so there is no network to set up. It reconnects when your laptop wakes.

It needs a Pro, Max, Ultra, Team or Enterprise plan. On Team and Enterprise, an
Owner has to turn it on. While you are connected, the session transcript is
stored on Anthropic's servers to keep your devices in sync. Source:
[Remote Control documentation](https://code.claude.com/docs/en/remote-control).

### When Remote Control is not available

- **You use an API key or token.** Claude Code says `Remote Control requires
  claude.ai subscription auth`.
- **You use Amazon Bedrock, Google Cloud's Agent Platform, Microsoft Foundry or
  an LLM gateway.** Claude Code says `Remote Control is only available when
  using Claude via api.anthropic.com`.
- **Your organization turned it off** or has Zero Data Retention.

Wrapper shares the terminal, so it does not depend on how Claude Code signs in
and works in the first two cases. In the third, check your organization's
policy before you use any remote tool.

## Codex in the ChatGPT app

Turn on remote access in the ChatGPT desktop app and scan its QR code with
your phone. The phone and the computer use the same ChatGPT account, and the
desktop app has to stay open. You can review output, diffs and approvals.

You can't set it up from the Codex CLI or IDE extension. Sources:
[OpenAI's remote connections guide](https://learn.chatgpt.com/docs/remote-connections)
and [its announcement](https://openai.com/index/work-with-codex-from-anywhere/).

## SSH with tmux

Start the agent in tmux on a machine that runs an SSH server, then attach from
any SSH client. It is free, mature and works with every program. You set up
the keys, the network route and a phone client yourself, and a guest needs a
login on your machine.

## Wrapper

Run `wrapper share -- claude`, `wrapper share -- codex` or any other command
and scan the QR code. The phone or second computer gets the real terminal,
end-to-end encrypted, from your computer. There is no Wrapper account or relay.
You can pair a guest who watches and cannot type.

The CLI is free for personal and internal use. The viewer is a separate app.
{viewerCost}

Its limits: no Android app, no push notifications to the phone, and Windows
only through WSL 2. You choose the network route yourself when you leave your
Wi-Fi. The source is public under a
[source-available license](/license/), not an open-source one.

Wrapper and tmux work well together. On a server, start `wrapper share`
[inside tmux](https://docs.wrapper.sh/guides/linux-remote.html) so it survives
the end of your SSH connection.

## Set one up

- [Claude Code from your phone](/claude-code-from-phone/)
- [The Codex CLI from your phone](/codex-from-phone/)
- [A shared terminal session](/share-terminal/)

Wrapper is not affiliated with Anthropic or OpenAI.
