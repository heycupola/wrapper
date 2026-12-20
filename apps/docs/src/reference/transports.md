# Connection paths

A paired device connects to the gateway on your computer. There is no relay in
between that the maintainers run. This page explains which paths exist, the
order Wrapper offers them in, and what each one exposes.

## The address list

The gateway gives each device a list of addresses, at most six, in this order:

1. Private local network addresses of active interfaces, as
   `ws://<ip>:<port>`.
2. A Tailscale address, when the computer has one (`100.64.0.0/10`).
3. Hosts from `gateway.hosts` in `config.json`, as written.
4. The Cloudflare quick tunnel address, when remote access is on.

A device stores the list. Every time it connects, by any path, the gateway sends
the current list and the device replaces its copy.

The device tries all stored addresses at once. Private addresses (local
network, Tailscale, `.local`, loopback) start right away and the others 400 ms
later. The first connection that logs in wins, and the rest are closed.

`wrapper gateway status` shows the current list.

## Local network

The most reliable path. The device and the computer must be able to reach each
other directly.

- Guest Wi-Fi, "client isolation", and many office networks block this.
- WSL 2's default NAT hides the Linux address from other devices. See
  [Windows networking](../guides/windows.md#network).
- The macOS firewall may ask whether to allow incoming connections for
  `wrapper`. Allow it, or pairing over the local network fails.
- Nothing leaves your network.

## Tailscale and other private networks

The recommended path from outside your network. Install Tailscale on the
computer and on the device and sign in to the same tailnet. Wrapper finds the
Tailscale address by itself.

For any other VPN, or a private DNS name, add the address to `gateway.hosts`:

```json
{ "gateway": { "hosts": ["ws://devbox.example.internal:9727"] } }
```

On iOS use the LAN or Tailscale IPv4 address, a `.local` name, or a
`wss://` endpoint with a trusted certificate. iOS blocks plain `ws://` to
other fully qualified hostnames, including MagicDNS names. Wrapper's own
end-to-end encryption applies in every case.

Tailscale's own encryption and coordination apply in addition to Wrapper's. The
VPN provider sees what its service normally records.

## Cloudflare quick tunnel

Optional and off until you allow it. Wrapper asks once on the first
`wrapper share`, or you turn it on with `wrapper remote on`.

When it is on, the gateway runs:

```text
cloudflared tunnel --url http://127.0.0.1:<port>
```

`cloudflared` connects out to Cloudflare and receives a random
`https://<words>.trycloudflare.com` address. Devices connect to it as `wss://`.
No Cloudflare account is used. Wrapper uses `cloudflared` from your `PATH`. If
it is missing, Wrapper asks before it downloads a copy, and never downloads one
without asking.

What to expect:

- **The address is temporary.** It changes every time the gateway restarts. A
  device learns the new address only when it connects by another path, or when
  you pair it again.
- **It can fail.** Quick tunnels are a Cloudflare testing feature with no uptime
  guarantee. Some networks and DNS resolvers fail to resolve
  `trycloudflare.com`. Cloudflare can change or limit the service at any time.
- **Cloudflare sees metadata.** It sees your computer's IP address, each
  device's IP address, the tunnel hostname, connection times, and traffic
  sizes. It cannot read terminal content, because Wrapper encrypts it end to
  end before it enters the tunnel.

Turn it off with `wrapper remote off`.

## What Wrapper does not do

- It does not open ports on your router and does not use UPnP.
- It does not relay traffic through a server run by the maintainers.
- It does not try peer-to-peer NAT traversal.

Forwarding the gateway port to the internet is not recommended. Use Tailscale
or the tunnel instead.

## Ports and encryption

| Setting           | Default                                   |
| ----------------- | ----------------------------------------- |
| Gateway port      | `9727` (`9728` with `WRAPPER_ENV=development`) |
| Override          | `WRAPPER_GATEWAY_PORT` or `gateway.port`  |
| Listen address    | `0.0.0.0`, or `gateway.bind`              |
| Health check      | `GET /healthz` returns `{"ok":true,"service":"wrapper-gateway"}` |
| Device channel    | WebSocket at `/v1/channel`                |

Every message on the device channel is encrypted with
`Noise_NK_25519_ChaChaPoly_SHA256`. The device knows the gateway's public key
from pairing, so the network path, including a tunnel, is untrusted and sees
only ciphertext. The full wire format is in the
[gateway protocol](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md).
