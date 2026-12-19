# Remote share

Sharing lets your paired devices open a session: the [iOS or Android
viewer](mobile-viewer.md), or another computer running `wrapper`.
Your computer is the server. There is no account and no hosted relay.

A session is either **local** or **shared**. A local session is reachable only
from this computer. A shared session is also open to paired devices.

## Share a session

```bash
wrapper share                # share your shell
wrapper share -- claude      # share one command
wrapper share --writable     # let view-only devices type from the start
```

For AI coding CLIs, see [AI coding from your phone](ai-coding.md).

In a running Wrapper session, hold **Control**, press **backslash** (`\`),
release both keys, then press `s`. The last key is a separate keystroke.

When you share, Wrapper starts the **gateway** if it is not running. The gateway
is one background process per user. It lets paired devices reach shared
sessions. It stops by itself about 60 seconds after the last shared session,
pairing window, and connected device are gone.

The first time you share from an interactive terminal, Wrapper asks once
whether to allow the optional Cloudflare quick tunnel. It saves your answer.
Change it later with [`wrapper remote`](#remote-access-away-from-your-network).

If no device is paired yet, `wrapper share` shows a pairing QR code. Once a
device is paired, sharing does not show a code again. Pairings survive restarts,
upgrades, and unsharing until you revoke them.

## Stop sharing

Press `Ctrl+\` then `u`, or end the session. Devices attached to that session
are disconnected right away. Unsharing also turns guest typing off.

## Pair a device

```bash
wrapper pair               # new device gets owner access
wrapper pair --view-only   # new device can only watch
```

Wrapper shows a QR code, a pairing link, and a code like `7N4K-W02M`. Scan the
QR code in the viewer, or paste the link on another computer.

A pairing window:

- lasts 5 minutes;
- works once, for the first device that uses it;
- closes after 5 wrong codes.

Treat the QR code and link like a password while the window is open. Anyone who
uses it first gets a device on your computer. Do not show it on a screen share
or a stream.

Pairing only works when the device can reach your computer by one of the
addresses in the code. See [Connection paths](../reference/transports.md).

## Pair another computer

On the computer that will connect, run this, paste the private link, and
press Enter. The `-` keeps the link out of your shell's command history and
the process list. `--name` is optional and sets a local alias.

```bash
wrapper remote add - --name work
```

Then attach to a shared session there:

```bash
wrapper attach --remote work
wrapper attach --remote work --id <session-id>
```

Without an alias, use the name of the paired computer. Detach with `Ctrl+\` then `d`.

## Who can type

| Device role | Sees                | Can type                                       |
| ----------- | ------------------- | ---------------------------------------------- |
| Owner       | All shared sessions | Always                                         |
| View-only   | All shared sessions | Only while guest typing is on for that session |

Turn guest typing on or off in the host terminal with `Ctrl+\` then `w`. The
change applies to attached devices immediately.

An owner device has full control of your shell, the same as you at your
keyboard. Pair as owner only devices you own.

## Manage devices

```bash
wrapper devices               # list paired devices
wrapper devices revoke <id>   # remove one and disconnect it
wrapper gateway status        # port, addresses, connected devices
wrapper gateway stop          # stop the gateway now
```

Stopping the gateway does not unshare sessions. The next share starts it again.

## Remote access away from your network

```bash
wrapper remote status   # current setting and tunnel address, if any
wrapper remote on       # allow the Cloudflare quick tunnel
wrapper remote off      # local network, VPN, and configured hosts only
```

Without the tunnel, a device reaches your computer over your local network, over
Tailscale, or over a host you list in `config.json`. With the tunnel on, it can
also use a temporary `trycloudflare.com` address.

Be realistic about remote access:

- The local network is the most reliable path. Guest Wi-Fi and some office
  networks block devices from reaching each other.
- Tailscale or a similar private network is the recommended way to connect from
  elsewhere.
- The quick tunnel address changes every time the gateway restarts. A device
  learns the new address the next time it connects by another path, or when you
  pair it again. Away from home, that may mean you cannot reconnect until you
  are back on a known network.
- Cloudflare quick tunnels are meant for testing. They have no uptime guarantee,
  and some networks fail to resolve `trycloudflare.com`.

Details, including what Cloudflare can see, are in
[Connection paths](../reference/transports.md).
