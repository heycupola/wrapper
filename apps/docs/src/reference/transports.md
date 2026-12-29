# Networks and tunnels

A pairing tells a device **which computer to trust**. It still needs a
working network path to that computer. Wrapper doesn't run a relay or
directory service to find an offline host.

| Where you're connecting from | What to use |
| --- | --- |
| A second terminal on the host | [Local attach](../guides/local-attach.md). No gateway needed. |
| The same Wi-Fi or wired network | [Direct LAN connection](#local-network) |
| Away from home or on a VPS | [Tailscale or another private network](#tailscale-and-other-private-networks) |
| A different network, for a short time | [Optional Cloudflare quick tunnel](#cloudflare-quick-tunnel) |

Run these in a separate terminal on the host while a session is shared:

```bash
wrapper gateway status
wrapper remote status
```

The first command lists addresses and connected devices. The second shows
the **tunnel** preference and its live status. `Remote access: off` means
the tunnel is off. Devices can still connect directly.

## Local network

For two devices on a trusted network, decline the first-share tunnel
prompt. The gateway advertises private IPv4 addresses such as
`ws://192.168.1.20:9727`. Both devices must be able to communicate on
that network.

Guest Wi-Fi and some office networks isolate clients from one another.
On macOS, check whether the firewall permits incoming connections to
`wrapper` on your trusted network. On [Windows with WSL 2](../guides/windows.md#network),
the Linux address may be behind NAT.

## Tailscale and other private networks

For a connection you can use regularly away from home. The
[step-by-step guide](../guides/away-from-home.md) covers the whole setup.

1. Connect the host and your device to the same Tailscale network. Allow
   the device to reach the host's gateway port in your network policy.
2. Start `wrapper share` on the host. In another terminal, check
   `wrapper gateway status` for the host's `100.x.x.x` address.
3. Pair or reconnect while a known route still works. Test from a different
   network before you depend on the connection.

For a private DNS name or another VPN, add a reachable address to
[`gateway.hosts`](../configuration/environment.md#settings-file) on the host:

```json
{ "gateway": { "hosts": ["ws://devbox.example.internal:9727"] } }
```

This advertises an address. It doesn't create a DNS record, set up a VPN,
change the listening interface, or add TLS. For iOS, use a LAN or Tailscale
IPv4 address, a `.local` name, or a `wss://` endpoint with a trusted
certificate. iOS restricts plain `ws://` connections to other DNS names,
including MagicDNS names.

If you bind the gateway to one VPN address on a server, only that interface
can accept connections. See [Linux server setup](../guides/linux-remote.md#limit-where-the-gateway-listens).

## Cloudflare quick tunnel

The tunnel is optional. On your first interactive `wrapper share`, you can
allow it or press Enter to decline. To enable it later, run this on the host
and confirm the prompt:

```bash
wrapper remote on
```

Wrapper uses `cloudflared` on your `PATH` or its verified local copy. If
neither is present, the prompt asks permission to download and verify it.
The helper connects out to Cloudflare and back to the gateway on
`127.0.0.1`. Use the default bind (`0.0.0.0`) or `127.0.0.1`, not a single
LAN or VPN address.

`remote on` saves your preference. It doesn't start the gateway. With
`wrapper share` or `wrapper pair` running, check `wrapper remote status`
for `connected` and `wrapper gateway status` for a `wss://…trycloudflare.com`
address. If a QR code was created before the tunnel was ready, generate a
fresh link or connect once over the LAN to learn the new address.

**The address is temporary.** A gateway or tunnel restart can change it.
Quick tunnels have no uptime guarantee. If the old tunnel was your only
route, you may need someone at the host to help you reconnect. Keep a
private network or SSH route for long-running work.

Cloudflare can see IP addresses, the tunnel hostname, timing, and traffic
sizes. Terminal content is encrypted before entering the tunnel. Turn it
off with `wrapper remote off`. To remove a device's access on *all* paths,
[revoke it](../guides/devices.md#revoke-a-device).

## The address list

Pairing includes up to six addresses: private LAN IPv4 addresses, one
Tailscale address (`100.64.0.0/10`), configured hosts, and a working tunnel
if enabled. The gateway drops LAN entries first if the list would overflow.

The list isn't a strict fallback order. The CLI tries private addresses,
loopback, and `.local` names immediately. It starts the other attempts
400 ms later. For an already paired computer, the first authenticated
connection wins. During pairing, the CLI sends the one-use code on only
one connection.

On a successful connection the device learns the current list. If every
saved address is stale, [refresh the addresses with a new link](../guides/remote-share.md#remote-access-away-from-your-network)
or reconnect on a known network.

## Slow and unreliable networks

From v0.5.0 on, a paired device follows the **screen** instead of the raw
output, on every path above. This needs v0.5.0 on the host, and v0.5.0 of the
CLI or version 0.3.0 of the iPhone and iPad app on the device. With an older
version on either side, both use the raw output as before.

- **The connection can't keep up:** the host sends what changed between the
  last screen the device has and the current one. Screens in between are
  skipped, so old frames don't queue up in front of the current one.
- **The connection drops:** the device reconnects by itself and gets the
  current screen, however much the program printed in the meantime. The
  program doesn't notice.
- **The round trip is long:** a character you type appears dimmed right away
  and turns solid once the program has shown it. Wrapper does this only after
  the prompt has shown an earlier character, never at a password prompt, and
  never on a device that can't type.
- **You want to scroll back:** lines that were skipped are fetched when the
  program is quiet. The host keeps at least the last 5,000 lines.

The original terminal on the host always gets the program's own output,
unchanged. Not carried to the device: inline images, and desktop
notifications that a program sends itself.

### Measure it

The [repository](../development/setup.md) has a test that puts a slow
network between a real host and a simulated device, and plays recordings of
Claude Code, Codex, `htop` and `vim`:

```bash
cargo build --release -p wrapper
cargo xtask net --trip 300 --loss 5 --minutes 10
```

`--trip` is the round trip in milliseconds, `--loss` the share of lost
packets in percent. It prints the bytes sent with and without screen sync, how
long a key takes, and what happens after 30 seconds without a network. A lost
packet is simulated as a delay, the way TCP shows it to a program.

## What Wrapper does not do

Wrapper doesn't open router ports, change firewall rules, or negotiate NAT
traversal. Don't forward the gateway port to the public internet. A
reachable private address or outbound tunnel is enough.

## Ports and encryption

| Setting           | Default                                   |
| ----------------- | ----------------------------------------- |
| Gateway port      | `9727` (`9728` with `WRAPPER_ENV=development`) |
| Override          | `WRAPPER_GATEWAY_PORT` or `gateway.port`  |
| Listen address    | `0.0.0.0`, or `gateway.bind`              |
| Health check      | `GET /healthz` returns `{"ok":true,"service":"wrapper-gateway"}` |
| Device channel    | WebSocket at `/v1/channel`                |

Wrapper encrypts device messages end to end with Noise, including over
`ws://`. The device checks the host key learned during pairing. The public
health check only indicates reachability, not permission to open a session.
See [Security and privacy](../configuration/security.md) and the
[gateway protocol](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md).
