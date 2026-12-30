# Keep a session running on a Linux server

Run the job on a Linux desktop, home server, or VPS so your laptop can sleep.
Use SSH to start the work, **tmux** to keep the host terminal open after
logout, and **Wrapper** to join it from your devices.

Setting up a new VPS for your phone? Follow
[Use Wrapper away from home](away-from-home.md#on-a-vps) first. This page
explains the server's options in more detail.

## Install

From your laptop, connect to the server. Replace `devbox` with your SSH host:

```bash
ssh devbox
```

On the server, [install the CLI](installation.md) as the user who owns the
project. Install `tmux` with your distribution's package manager. Check
that `wrapper --help` lists `pair` and that `tmux -V` prints a version.
Your project, dependencies, and any [coding agent](ai-coding.md) must be on
the server too.

## Choose how to reach it

The viewer connects to Wrapper's gateway, not to your SSH connection.
Set up that network path **before** generating a pairing link.

- **Home server on the same LAN:** use the private network address.
- **Outside the LAN:** run Tailscale on both ends. Wrapper picks up the
  server's Tailscale IPv4 address. For another VPN or a private hostname,
  [configure `gateway.hosts`](../reference/transports.md#tailscale-and-other-private-networks).
- **Temporary access:** `wrapper remote on` lets the gateway use a
  [Cloudflare quick tunnel](../reference/transports.md#cloudflare-quick-tunnel).
  Its address can change. Keep an independent way back in, such as SSH.

## Limit where the gateway listens

On a VPS, keep TCP `9727` closed to the public internet. The gateway listens
on all IPv4 interfaces by default. Restrict inbound traffic to your private
network or bind the gateway to the server's private IP. For example, merge
this into your [private `config.json`](../configuration/environment.md#settings-file),
using the server's actual Tailscale address:

```json
{ "gateway": { "bind": "100.101.102.103" } }
```

This example is for a direct VPN connection. A quick tunnel needs to reach
`127.0.0.1`, so it cannot use this bind setting. For a tunnel-only server,
bind to `127.0.0.1` instead. Restart an existing gateway after changing
`bind` as described in [Settings and files](../configuration/environment.md#settings-file).

## Share a session over SSH

On the server, change to the project directory and start tmux from a plain
SSH shell:

```bash
tmux new -s work
```

Then start the host **inside** tmux:

```bash
wrapper share
```

1. If asked about the tunnel, decline for a LAN or VPN. For your first
   device, [scan the QR code on your phone](mobile-viewer.md) or
   [use the private link on your laptop](remote-share.md#pair-another-computer).
   For an additional device, run `wrapper pair` in a separate SSH window.
2. At the shared prompt, run your program. Open the session from the paired
   device and check that you see the output.
3. In the SSH window, use **tmux's** default shortcut: press `Ctrl+b`,
   release, then `d`. Check that you're back at the SSH prompt before
   logging out. The shared shell stays in tmux.

Without tmux or a similar terminal manager, losing the original SSH terminal
can end the Wrapper session. The viewer's own connection is not part of this:
when it drops, `wrapper attach --remote` and the mobile apps
[reconnect to the same session](../reference/transports.md#slow-and-unreliable-networks).
Detaching a Wrapper **viewer** with `Ctrl+\`
then `d` doesn't detach tmux or protect the host from logout.

## Return to the host controls

Reconnect over SSH as the same user. Check the host and rejoin tmux:

```bash
wrapper status
wrapper gateway status
tmux attach -t work
```

You're back at the original host terminal. Press `Ctrl+\` then `u` to stop
sharing, or `Ctrl+\` then `s` to share again. Exit the wrapped shell when
the job is finished. Neither tmux nor Wrapper restores a process after the
server reboots.

## Optional: wrap every terminal

If [shell integration](installation.md#optional-wrap-every-new-terminal)
already wraps the SSH shell, don't start another Wrapper session inside it.
For the tmux recipe, use a login that skips the integration by setting
`WRAPPER_DISABLE=1` before the interactive shell starts.
