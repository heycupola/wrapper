---
title: "Claude Code Remote Control alternatives compared"
description: "Five ways to reach a coding agent on your computer from a phone: Wrapper, Claude Code Remote Control, Codex in the ChatGPT app, T3 Code, and SSH or Mosh with tmux."
updated: 2026-12-30
guide: true
---

All of them let you follow work on your own computer from somewhere else. The
short version:

- **Claude Code Remote Control** if you only use Claude Code with a claude.ai
  subscription.
- **Codex in the ChatGPT app** if you use Codex in the ChatGPT desktop app.
- **T3 Code** if you use several agents and would rather have an app with
  threads and diffs than a terminal.
- **SSH or Mosh with tmux** if you want standard tools and already manage SSH
  keys. Mosh is the better of the two on a bad network.
- **Wrapper** if you use more than one agent, use the Codex CLI, sign in to
  Claude Code with an API key, or want a guest to watch without typing.

We make Wrapper. The facts about the others come from their own documentation,
linked below, checked on December 23, 2026, and for T3 Code and Mosh on
December 29.

| | Wrapper | Claude Code Remote Control | Codex in the ChatGPT app | T3 Code | SSH or Mosh with tmux |
| --- | --- | --- | --- | --- | --- |
| What you see | The live terminal | A Claude Code chat | A Codex chat | Threads and diffs in its own app | The live terminal |
| Works with | Any terminal program | Claude Code | Codex in the desktop app, including its SSH hosts | Claude Code, Codex and other supported agents | Any terminal program |
| Computer | macOS, Linux, Windows via WSL 2 | Where Claude Code runs | macOS, Windows | macOS, Windows, Linux | Any SSH server, for Mosh with `mosh-server` |
| Phone | iPhone, iPad | iOS, Android, browser | iOS, Android | iOS, Android, browser | Any SSH client, for Mosh one that supports it |
| Account | None | claude.ai subscription | ChatGPT | None on your own network, a T3 account for T3 Connect | A login on the computer |
| Traffic goes through | LAN, VPN or optional tunnel | Anthropic's API | OpenAI's relay | LAN, VPN or a Cloudflare tunnel | LAN, VPN or open port, for Mosh also UDP |
| Session stored by a provider | No | Yes, while connected | Not stated | No | No |
| Push notifications | Yes, when an agent waits. Sealed so that only your phone can read them | Yes | Yes | Yes, through T3 Connect | No |
| Price | Free CLI, [separate viewer app](/#viewer) | Part of the subscription | Part of ChatGPT, including the Free plan | Free, open source | Free tools |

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

## T3 Code

T3 Code runs on your computer and drives the agents you are signed in to,
among them Claude Code, Codex and OpenCode. You don't see their terminal. Its
desktop, web and phone apps draw the conversation, the diffs and the approvals
themselves, so little has to cross a slow network. It can also open a terminal
on the host.

It is free and MIT-licensed. Devices connect over your LAN, Tailscale or T3
Connect, which needs an account and covers three computers for free. Sources:
[T3 Code on GitHub](https://github.com/pingdotgg/t3code) and
[its remote access guide](https://github.com/pingdotgg/t3code/blob/main/docs/user/remote-access.md).

Choose it if you want one app for the agents it supports. Choose Wrapper if you
want the agent's own terminal with all its commands, or share things that
aren't agents.

## SSH or Mosh with tmux

Start the agent in tmux on a machine that runs an SSH server, then attach from
any SSH client. It is free, mature and works with every program. You set up
the keys, the network route and a phone client yourself, and a guest needs a
login on your machine.

[Mosh](https://mosh.org/) signs in over SSH and then sends the state of the
screen over UDP. It stays connected when you change networks or your laptop
sleeps, and shows what you type before the server answers. It needs
`mosh-server` on the computer and an open UDP port, and it carries only the
visible screen, so you scroll back in tmux.

From v0.5.0 on, Wrapper also sends the screen instead of every redraw, and
fetches older lines separately. See
[a terminal on a bad network](/bad-network/).

## Wrapper

Run `wrapper share -- claude`, `wrapper share -- codex` or any other command
and scan the QR code. The phone or second computer gets the real terminal,
end-to-end encrypted, from your computer. There is no Wrapper account, and the
terminal never passes through a server of ours.
You can pair a guest who watches and cannot type.

The CLI is free for personal and internal use. The viewer is a separate app.
[viewerCost]

From v0.6.0 on, the phone can get a
[notification when an agent waits](https://docs.wrapper.sh/guides/ai-coding.html#get-a-notification-on-your-phone).
That notification is the one thing that goes through a relay of ours, sealed so
that the relay and Apple can't read it.

Its limits: no Android app, and Windows only through WSL 2. You choose the network route yourself when you leave your
Wi-Fi. The source is public under a
[source-available license](/license/), not an open-source one.

Wrapper and tmux work well together. On a server, start `wrapper share`
[inside tmux](https://docs.wrapper.sh/guides/linux-remote.html) so it survives
the end of your SSH connection.

## Set one up

- [Claude Code from your phone](/claude-code-from-phone/)
- [The Codex CLI from your phone](/codex-from-phone/)
- [A shared terminal session](/share-terminal/)
- [A terminal on a bad network](/bad-network/)

Wrapper is not affiliated with Anthropic, OpenAI, T3 Tools or Mosh.
