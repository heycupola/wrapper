# Always-on Linux host

A Linux desktop, home server, VPS, or dev box can host your sessions, so you do
not need Wrapper on your laptop. The shell, files, and credentials stay on the
box.

## Install

On the Linux host, [install the local-first CLI](installation.md), for
example with the [install script](installation.md#install-script) or a
[`.deb` or `.rpm`](installation.md#linux-packages).
Check that you have the local-first CLI, not Classic:

```bash
wrapper --help   # lists pair, remote and gateway
```

An always-on host suits long [AI coding](ai-coding.md) runs.

Supported: `linux-arm64` and `linux-x86_64`.

## Choose how to reach it

A server is rarely on the same network as your phone or laptop. Pick one:

- **Tailscale (recommended).** Install Tailscale on the host and on each
  device. Wrapper finds the host's Tailscale address by itself.
- **Your own VPN or private DNS name.** Add the address to `gateway.hosts` in
  `~/.config/wrapper/config.json`:

  ```json
  { "gateway": { "hosts": ["ws://devbox.example.internal:9727"] } }
  ```

- **Cloudflare quick tunnel.** `wrapper remote on`. Needs `cloudflared`. The
  address changes when the gateway restarts. See
  [Connection paths](../reference/transports.md).

## Limit where the gateway listens

The gateway listens on all interfaces (`0.0.0.0`) by default. Every connection is
encrypted and must use a paired credential, but on a server with a public IP
address you should still keep the port closed to the internet. Either block
port `9727` in your firewall, or bind the gateway to the private address only:

```json
{ "gateway": { "bind": "100.101.102.103" } }
```

Replace the example with the host's Tailscale or VPN address.

## Share a session over SSH

Wrapper's session host needs a terminal. Over SSH:

```bash
ssh devbox
wrapper share
```

The pairing QR code is drawn in your SSH terminal, so you can scan it from your
phone. For another computer, copy the pairing link instead.

The session ends when you close the SSH connection. To keep it running after you
log out, start it inside tmux or screen:

```bash
tmux new -s work 'wrapper share'
```

Detach from tmux with `Ctrl+b` then `d`. Paired devices can still open the
shared session.

## Optional: wrap every terminal

```bash
wrapper install --dry-run
wrapper install
```

Remove it with `wrapper uninstall`. Skip one shell with `WRAPPER_DISABLE=1`.

## Related

- [Remote share](remote-share.md)
- [Security and privacy](../configuration/security.md)
- [CLI reference](../reference/cli.md)
