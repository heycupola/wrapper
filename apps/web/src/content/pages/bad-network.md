---
title: "Use a terminal on a bad network"
description: "Why a remote terminal with Claude Code or Codex falls behind on a slow or unreliable connection, and what helps: tmux, Mosh or Wrapper."
updated: 2026-12-29
guide: true
---

On a train, on hotel Wi-Fi or on weak cellular data, a remote terminal shows
old output, reacts late to keys and then disconnects. The programs on the
computer are fine. The connection between is the problem.

## Why it falls behind

A terminal program draws by sending text. Coding agents such as Claude Code and
Codex redraw part of the screen many times a second, for example to turn a
spinner. SSH delivers all of it, in order. When the network is slower than the
program, old redraws queue up in front of the current screen, and so does the
answer to `Ctrl+C`.

A lost packet makes everything behind it wait. When the connection breaks, the
program started over SSH ends with it.

## What helps

| | SSH | SSH with tmux | Mosh with tmux | Wrapper 0.5.0 |
| --- | --- | --- | --- | --- |
| The program survives a drop | No | Yes | Yes | Yes |
| Reconnects by itself | No | No | Yes | Yes |
| Skips old redraws | No | No | Yes | Yes |
| Shows typing before the computer answers | No | No | Yes | Yes |
| Scroll back | Yes | In tmux | In tmux | Yes |
| Needs | SSH server | SSH server | SSH server and an open UDP port | LAN, VPN or its tunnel |

**tmux** is the least you should use for a long run. After a drop, connect again
and run `tmux attach`.

**[Mosh](https://mosh.org/)** solves the network part for any SSH server where
you can install it and open a UDP port. It synchronizes only the visible
screen.

**Wrapper** does the same for a session you share from your own computer or a
server. It works over an ordinary WebSocket, so it needs no UDP, and fetches
older lines separately.

An app that draws its own interface, such as T3 Code, avoids the problem in
another way: it doesn't send a terminal at all. The [comparison](/compare/) has
the differences.

## Use Wrapper

1. [Install the CLI](/#install), v0.5.0 or later, on the computer that runs the
   work. On another computer that connects to it, install the same version. The
   iPhone and iPad app does this from version 0.3.0 on. Earlier versions
   connect, but get every redraw.
2. Start the program. On a server, start it
   [inside tmux](https://docs.wrapper.sh/guides/linux-remote.html).

   ```bash
   wrapper share -- claude
   ```

3. Pair the device while you are still on a good network, and
   [set up a route for when you're away](https://docs.wrapper.sh/guides/away-from-home.html).

There is nothing to turn on. When the network can't keep up, the device skips
to the current screen. After a drop it reconnects and gets the current screen.
Characters you type appear dimmed until the computer has shown them, except at
a password prompt.

## What we measured

We played recordings of real programs through a real Wrapper host, over a
simulated network with 300 ms there and back and 5% lost packets.

| | Every redraw | Wrapper 0.5.0 |
| --- | --- | --- |
| Output faster than the network, for 10 minutes | Disconnected after about 10 seconds | Stayed connected |
| Claude Code, one answer | 44 KB | 41 KB |
| Codex, one answer | 155 KB | 59 KB |
| `htop` | 71 KB | 55 KB |
| `vim`, scrolling and editing | 148 KB | 124 KB |

The KB column counts what the device received, and for Wrapper also its
confirmations. For Claude Code there is almost no saving. The gain is that the
connection holds and the screen is current. The simulation is not a phone on a
real train, and Claude Code and Codex got prepared answers instead of a model's.

You can repeat it, also with a recording of your own:

```bash
git clone https://github.com/heycupola/wrapper && cd wrapper
cargo build --release -p wrapper
cargo xtask net --trip 300 --loss 5 --minutes 10
```

[The recordings](https://github.com/heycupola/wrapper/tree/main/tools/recordings)
are in the repository.

## What it doesn't solve

- **No connection at all.** You see the last screen until it returns.
- **A sleeping computer.** Keep it awake, or run the work on a server.
- **Images in the terminal.** They aren't sent to the device.

Wrapper is not affiliated with Anthropic, OpenAI, T3 Tools or Mosh.
