<!-- title: Wrapper vs. Claude Code Remote Control vs. SSH and tmux -->
<!-- description: Four ways to reach a coding agent on your own computer: Wrapper, Claude Code Remote Control, Codex in ChatGPT, and SSH with tmux. When to choose each. -->

# Compare Wrapper, Remote Control, and SSH

There are several ways to get back to a coding agent or terminal that runs
on your own computer. This page says what each one is good at, including
when Wrapper is not the right choice. The facts about other products come
from their documentation, checked in December 2026.

| | Wrapper | Claude Code Remote Control | Codex in ChatGPT mobile | SSH and tmux |
| --- | --- | --- | --- | --- |
| **What you get back to** | The live terminal | Claude Code sessions | Codex chats on the host | A shell and its tmux sessions |
| **Works with** | Any terminal program | Claude Code | Codex | Any terminal program |
| **Host** | macOS, Linux, Windows with WSL 2 | Where Claude Code runs | macOS or Windows with the ChatGPT desktop app | Any computer with an SSH server |
| **Other device** | Another computer, iPhone, or iPad | Browser, iOS, or Android | iOS or Android | Any SSH client |
| **Account** | None for Wrapper | Claude subscription; no API keys | ChatGPT, the same on both devices | A user account on the host |
| **Path between devices** | Your LAN, VPN, or an optional tunnel | Anthropic's API | OpenAI's relay | Your LAN, VPN, or an open port |
| **Phone notifications** | No | Yes | Yes | No |

## When to choose each one

**Choose Wrapper** when you want the terminal itself on both screens. The
same session can hold Claude Code, then `git diff`, then your tests. It also
suits you if you switch between agents, use an API key, or want no
vendor's server between your devices. Terminal traffic is
[encrypted end to end](../configuration/security.md), and a guest can
[watch without typing](devices.md#let-someone-watch).

**Choose Claude Code Remote Control** when you only use Claude Code with a
Claude subscription. You get a chat view made for a phone, an Android app,
and push notifications. It needs no VPN or tunnel. See
[Anthropic's guide](https://code.claude.com/docs/en/remote-control).

**Choose Codex in the ChatGPT app** when you work in the ChatGPT desktop
app on macOS or Windows. Setup starts there, not in the Codex CLI. See
[OpenAI's guide](https://learn.chatgpt.com/docs/remote-connections).

**Choose SSH and tmux** when you already have them set up and are happy
with an SSH client on your phone. Nothing else to install, and tmux keeps
the job running after you log out.

## What Wrapper doesn't do

- It has no Android app and no browser viewer.
- It doesn't send agent prompts to your phone as notifications.
- It can't take over a program that you started outside Wrapper.
- It doesn't find your computer for you. Away from home you need a
  [private network or a tunnel](../reference/transports.md).
- The iPhone and iPad viewer will need a
  [yearly subscription](mobile-viewer.md#availability). The CLI is free for
  personal use.

## Use them together

These tools don't exclude each other. On a server, use
[SSH to start the job, tmux to keep it open, and Wrapper to join it](linux-remote.md)
from a laptop or phone.

Wrapper is not affiliated with Anthropic or OpenAI.
