# Mobile viewer

The Wrapper iOS viewer is a native SwiftUI app for iPhone and iPad. It opens
sessions that you share from a Mac or Linux computer. The shell, files,
processes, and credentials stay on that computer. Commands typed on the phone
run there.

## Availability

> [!IMPORTANT]
> The iOS viewer is in private development. It is not in the App Store and has
> no public beta. Its source code is not public, and it is not covered by the
> MIT license of the Wrapper repository.

The QR codes that `wrapper` shows are pairing codes. They do not download an
app.

Until the viewer is available, use another computer as the device. See
[Pair another computer](remote-share.md#pair-another-computer).

Earlier beta builds used accounts and a hosted relay. They cannot pair with
this version of Wrapper.

## How the viewer connects

1. On your computer, run `wrapper share` (it shows a QR code if nothing is
   paired yet) or `wrapper pair`.
2. Scan the QR code in the viewer. The viewer stores its credential for that
   computer in the iOS Keychain.
3. The viewer lists the sessions you share. Open one to watch it, or to type if
   you are allowed to.

The phone must be able to reach your computer:

- on the same Wi-Fi network;
- over Tailscale, with Tailscale running on both the phone and the computer; or
- over the optional Cloudflare quick tunnel, if you turned it on with
  `wrapper remote on`.

See [Connection paths](../reference/transports.md) for the limits of each path.

## What the phone can do

| Pairing                    | Can do                                                    |
| -------------------------- | --------------------------------------------------------- |
| `wrapper pair`             | Watch and type in every shared session                     |
| `wrapper pair --view-only` | Watch; type only while guest typing is on (`Ctrl+\` `w`) |

The phone never sees sessions you have not shared. Unsharing a session
disconnects the phone from it at once.

## Remove a phone

```bash
wrapper devices
wrapper devices revoke <id>
```

Revoking deletes the device's credential on your computer and disconnects it.
Pair again to restore access.

## If the phone cannot connect

1. Check that the session is shared: `wrapper status`.
2. Check the addresses the gateway offers: `wrapper gateway status`.
3. Put the phone on the same network as the computer, or start Tailscale on
   both.
4. If the gateway restarted while the tunnel was your only path, pair again to
   give the phone the new tunnel address.

More in [Troubleshooting](../troubleshooting.md).
