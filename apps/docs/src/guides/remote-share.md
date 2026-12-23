<!-- title: Share a live terminal with another computer -->
<!-- description: Pair a laptop with your desktop or server once, attach to its running terminal session, and detach without stopping the program. -->

# Share a terminal with another computer

Use a laptop to pick up a session running on your desktop or server. The
**host** runs the program. The **laptop** shows its terminal and sends your
keystrokes back. You don't need a second copy of the project.

## Pair another computer

[Install Wrapper](installation.md) on both computers. Start on the same
network, or [set up a path between them](../reference/transports.md). If the
host is already showing a pairing link, skip to the laptop step.

**On the host**, run this in your project directory:

```bash
wrapper share
```

The first interactive share asks about a temporary Cloudflare tunnel. Choose
`n` for a LAN or VPN. If this is the first device, the host now shows a QR
code and a private link. Leave the prompt open. If a shell opened instead,
run `wrapper pair` in a **separate, unshared terminal** on the host.

**On the laptop**, give this host a name you'll remember:

```bash
wrapper remote add - --name work
```

Paste the **entire private link** at the prompt and press Enter. The `-`
reads it from standard input, keeping it out of command history and the
process list. Don't paste the short display code or just the network address.

Look for `Paired with work` on the laptop. Check the device name and role on
the host. Once the host shell has started, run this on the laptop:

```bash
wrapper attach --remote work
```

With one shared session, you join it immediately. With several, enter the
session number. Type `pwd` to check that you're in the host's directory.

## Return to a session

In the attached terminal, press `Ctrl+\`, release both keys, then press `d`.
This detaches the laptop. **Don't type `exit` to detach**: that would exit
the shell on the host.

Run `wrapper attach --remote work` again to return. `work` names the
computer on this laptop, not a session. To skip the picker, use
`wrapper attach --remote work --id <session-id>` with the full ID from
`wrapper status` **on the host**. Running `wrapper status` on the laptop
lists only sessions started on the laptop.

After v0.3.0, list the computers this laptop has paired with, or forget one:

```bash
wrapper remote list
wrapper remote remove work
```

Removing a computer deletes only the credential saved on the laptop. To revoke
the laptop too, run the `wrapper devices revoke` command it prints on the host.

## Share a session

After pairing, the host decides which sessions are available:

- `wrapper share` starts a shared shell. You can run several commands in it.
- `wrapper share -- claude` starts [one program](ai-coding.md). When it
  exits, the session ends.
- In a running Wrapper session, press `Ctrl+\` then `s` in its original
  terminal. This shares the existing session without starting another one.

Check `wrapper status` in a second terminal on the host. A row marked `local`
doesn't appear on the laptop. If you see `Not shared`, the program may still
be running locally. [Check the gateway](../troubleshooting.md#a-device-cannot-connect)
and retry with `Ctrl+\` then `s`.

## Stop sharing

Press `Ctrl+\` then `u` in the original host terminal. That session disappears
from paired devices and disconnects remote viewers. It continues running,
and you can still [attach locally](local-attach.md). Other sessions keep
their own sharing settings.

## Pair a device

Run `wrapper pair` on the host for each additional laptop or
[iPhone or iPad](mobile-viewer.md). Pairing starts the host's network
listener, called the **gateway**, but doesn't create or share a shell.
You can pair before starting any work.

The QR code and link represent the same one-use invitation. The first device
to use it wins. It expires in five minutes, after five wrong codes, or when
you cancel it with `Ctrl+C`. Keep it out of recordings and support requests.

## Who can type

`wrapper pair` gives your device owner access to all shared sessions. For a
guest, use [`wrapper pair --view-only`](devices.md#let-someone-watch) instead.
Only the original host terminal handles the share, unshare, and guest typing
shortcuts, even when you're attached as an owner.

## Manage devices

On the host, `wrapper devices` lists everyone paired, including offline
devices. `wrapper gateway status` shows who is connected now. To prevent a
device from returning, [revoke its device ID](devices.md#revoke-a-device).

## Remote access away from your network

The laptop needs a working address for the host each time it connects.
Before leaving, test the connection over [Tailscale or another VPN](../reference/transports.md#tailscale-and-other-private-networks).
`wrapper remote on` only enables the optional temporary tunnel. You don't
need it to connect over a LAN or VPN.

If all saved addresses changed, generate a fresh link on the host and run
`wrapper remote add - --name work` again on the laptop. With the same host
identity and a valid pairing, this updates addresses without changing your
role. Cancel the unused pairing prompt on the host with `Ctrl+C`.
