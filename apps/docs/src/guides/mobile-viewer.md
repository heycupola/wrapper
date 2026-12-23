<!-- title: Use your terminal from an iPhone or iPad -->
<!-- description: Pair an iPhone or iPad with a QR code to watch a build, answer a coding agent’s prompt, and type in a terminal that runs on your computer. -->

# Pair an iPhone or iPad

Use the iOS viewer to check a build or answer a [coding agent's
prompt](ai-coding.md). Your computer runs the command. You can close the
viewer and come back while the host session is still running.

## Availability

- **Computer:** [Wrapper CLI v0.3.0 or later](installation.md). Check that
  `wrapper --help` lists `pair`.
- **iPhone or iPad:** iOS or iPadOS 18 or later. [Open TestFlight](https://testflight.apple.com/join/EcExtPqx)
  and check for **viewer 0.2.0 or later**. The CLI and app have different
  version numbers.

If the only build asks you to sign in to Wrapper, it's the
[Classic](classic.md) viewer. It cannot scan a direct-pairing code. Until a
compatible build is available to you, [use another computer](remote-share.md).

The TestFlight beta is free. The App Store viewer will require a yearly
subscription to pair. The planned US price is **$9.99 a year** until you
cancel. See [viewer pricing](https://wrapper.sh/#viewer) and the
[app terms](https://wrapper.sh/terms-of-service/). The CLI doesn't require
a subscription.

> [!IMPORTANT]
> Install the app first. The QR code on your computer is a private pairing
> credential, not a download link. Don't post a screenshot of it.

## How the viewer connects

1. Connect both devices to the same private network. For a Windows host,
   [check WSL networking](windows.md#network) first.
2. On your computer, start a shared shell:

   ```bash
   wrapper share
   ```

   Decline the optional tunnel for a same-network connection. If you see a
   QR code, leave it on screen. If a device is already paired, the shell
   starts immediately. Run `wrapper pair` in another **private** terminal
   for the new phone.
3. In the viewer, scan the QR code or paste the private link. Compare the
   computer name and code with the ones on the host before confirming.
   If the terminal is too narrow for a QR code, use the link below the
   message.
4. Check for `Paired` on the computer. Open that computer in the viewer
   and select the shared session. Run `pwd` at the shell prompt on the host.
   You should see the same path on the phone.

If you started with `wrapper pair` alone, the computer can appear with **no
sessions**. Start `wrapper share` or press `Ctrl+\` then `s` in an existing
Wrapper session. Pairing by itself doesn't share anything.

## What the phone can do

An owner phone can type in **all** shared sessions. A phone paired with
`wrapper pair --view-only` can watch all of them but can type only when
the host [enables guest typing](devices.md#allow-typing-for-one-session).
Closing the viewer leaves the program running. Typing `exit` at the shell
prompt ends that shell for everyone.

The viewer stores its credential in the iOS Keychain. For the next session,
select the same computer. You don't need another code.

## Before leaving Wi-Fi

Keep the computer awake. To use cellular data, first connect both devices
to [Tailscale](../reference/transports.md#tailscale-and-other-private-networks)
or enable the [optional quick tunnel](../reference/transports.md#cloudflare-quick-tunnel)
on the host. Reconnect once while still on Wi-Fi to learn the new addresses.
Then turn off Wi-Fi on the phone and reopen the session to test the route.

The CLI's [doorbell](local-attach.md#doorbell) is a desktop notification,
not a phone alert.

## Remove a phone

If the phone is lost or you no longer use it, run `wrapper devices` on
the host. [Revoke its `dev_…` ID](devices.md#revoke-a-device) there, even if
the phone is offline. Removing the app alone doesn't revoke the pairing.

## If the phone cannot connect

- **No shared session:** check `wrapper status` on the host. It must say
  `shared`, not `local`.
- **Can't reach the computer:** check `wrapper gateway status`. For a direct
  connection, use the LAN or Tailscale IPv4 address. For a custom DNS name,
  use `wss://` with a trusted certificate.
- **Worked until a restart:** a tunnel may have a new address. Reconnect
  over the LAN or VPN, or scan a fresh link.

See [connection troubleshooting](../troubleshooting.md#a-device-cannot-connect).
