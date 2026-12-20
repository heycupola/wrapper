# Mobile viewer

The native iOS viewer opens sessions shared by the
[CLI on your computer](installation.md). Your shell, files and processes
stay on that computer. Commands typed on your phone run there too.

## Availability

The viewer runs on iPhone and iPad with iOS 18 or later.
[Open TestFlight](https://testflight.apple.com/join/EcExtPqx) to install it.
For QR pairing, use **viewer 0.2.0 or later**. Check the version in
TestFlight before installing. If the only build asks for a Wrapper account
or `wrapper auth login`, it belongs to [Wrapper Classic](classic.md) and
cannot pair. Wait for the direct-pairing build.

The TestFlight beta is free. In the App Store the viewer will be a yearly
subscription, and it will need an active subscription before it can pair
with a computer. The price is on [wrapper.sh](https://wrapper.sh/#viewer).

The app is distributed separately, with its own terms. Its source is
private and not covered by the CLI's license. Another computer running the same CLI can
[pair as a viewer](remote-share.md#pair-another-computer) without the app.

> [!IMPORTANT]
> A pairing QR code grants access to a computer. It is **not** an app
> download link. Only scan codes from a computer you trust. Never send a
> pairing code, pairing link or terminal screenshot in a support request.

## How the viewer connects

1. On your computer, run `wrapper share` (it shows a QR code if nothing is
   paired yet) or `wrapper pair`.
2. Scan the QR code in the viewer or paste the pairing link. Check the
   computer name and code. Credentials are kept in the iOS Keychain.
3. The viewer lists the sessions you share. Open one to watch it, or to type if
   you are allowed to.

The phone must be able to reach your computer:

- on the same Wi-Fi network;
- over Tailscale, with Tailscale running on both the phone and the computer; or
- over the optional Cloudflare quick tunnel, if you turned it on with
  `wrapper remote on`.

For WSL, see [Windows networking](windows.md#network). For configured
DNS names on iOS, use `wss://` with a trusted certificate or the gateway's
LAN or Tailscale IPv4 address. See [Connection paths](../reference/transports.md).

## What the phone can do

| Pairing                    | Can do                                                    |
| -------------------------- | --------------------------------------------------------- |
| `wrapper pair`             | Watch and type in every shared session                     |
| `wrapper pair --view-only` | Watch; type only while guest typing is on (`Ctrl+\` then `w`) |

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
