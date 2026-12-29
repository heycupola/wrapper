# Troubleshooting

Start on the **host**, the computer where the program runs. Use a second
terminal under the same user account. These commands don't change access:

```bash
wrapper --version
wrapper status
wrapper gateway status
wrapper devices
```

- **No session or `local`:** [check the host session](#no-sessions-listed).
- **`shared`, but the host is unreachable:** [check the gateway and network](#a-device-cannot-connect).
- **Can't add a device:** [check the pairing window](#pairing-fails).
- **Connected but can't type:** [check the device role](#i-can-watch-but-cant-type).
- **Slow, or the picture is behind:** [check the network and both versions](#the-screen-is-slow-or-behind).
- **Used to work:** [check saved addresses and credentials](#a-paired-device-stopped-working).

These results can include computer names, addresses, commands, and
directories. Don't post the raw output.

## `wrapper: command not found`

Open a new terminal and run `command -v wrapper`. On Windows, use the
[WSL distribution](guides/windows.md#start-a-session) where you installed it.

For a script installation, try `~/.wrapper/bin/wrapper --version`. If that
works, check that the profile your shell reads adds `~/.wrapper/bin` to
`PATH`. For a custom `WRAPPER_INSTALL_DIR`, add its `bin` directory yourself.
Cargo normally uses `~/.cargo/bin`, and APT and DNF use `/usr/bin`.

## `wrapper --version` shows an old version

`which -a wrapper` lists copies on your `PATH`. Compare the first path with
the one your installer updated. A script installation and a Homebrew
installation are independent. [Update the copy you use](guides/installation.md#update)
or adjust `PATH`, then open a new terminal.

## macOS prints `zsh: killed`

Classic v0.2 releases for Apple silicon carry an invalid code signature, so
macOS stops them at launch. Update with the
[install script](guides/installation.md#install-script), then open a new
terminal. If `which -a wrapper` still lists the old copy first,
[update that copy too](guides/installation.md#update).

## A command from an old guide fails

Run `wrapper --help`. `auth` means [Classic](guides/classic.md). `pair`
means the local-first CLI. On the latter, replace login and relay codes
with [device pairing](guides/remote-share.md). An iOS build that asks for
sign-in can't pair. [Check the viewer version](guides/mobile-viewer.md#availability).

## Already in a Wrapper session

`wrapper install` may have wrapped this terminal at startup. In the
original terminal press `Ctrl+\`, release both keys, then press `s`.
Start your program at that prompt. Don't run `wrapper share` or `wrapper run`
inside an existing Wrapper session.

## No sessions listed

- **`No active sessions.` on the host:** neither installing nor pairing
  starts a shell. Try `wrapper run -- sh` and [attach from another terminal](guides/local-attach.md).
  A command that already exited can't be reopened.
- **`local` on the host:** press `Ctrl+\` then `s` in that session's host
  terminal. Check that its row changes to `shared`.
- **`no sessions available` on another computer:** use
  `wrapper attach --remote work` with the alias you picked. Plain
  `wrapper attach` and `wrapper status` look only on the computer running
  those commands.
- **The SSH window closed:** a host session generally ends with its
  controlling terminal. For the next run, [start it inside tmux](guides/linux-remote.md#share-a-session-over-ssh).

## Local attach is refused

Use the full ID in `wrapper attach --id <session-id>` from a fresh
`wrapper status`, not the short tag in the title or a `dev_…` device ID.
For `--port`, use the local session port, not gateway port `9727`.

Check that both terminals use the same OS user, `WRAPPER_ENV`, and
`XDG_STATE_HOME`. [Development mode](configuration/environment.md#development-mode)
has a separate registry. The gateway and its logs aren't involved in
local attach.

## A device cannot connect

1. Wake the host. If `wrapper gateway status` says `Gateway is not running.`,
   press `Ctrl+\` then `s` in the host terminal. This also restarts a stopped
   gateway for a session already marked `shared`.
2. Look for an address the device can reach. `no usable address yet`
   means the gateway has nothing to include in a link. Connect the host
   to a [LAN or private network](reference/transports.md), or wait for the
   optional tunnel to become ready.
3. Check for guest Wi-Fi isolation, a firewall, or a `gateway.bind` value
   that excludes the interface. On Windows, see [WSL networking](guides/windows.md#network).
   A phone on cellular data can't use a home LAN address.
   [Set up a connection for away from home](guides/away-from-home.md).
4. For a direct `ws://` address, test the host's health check from another
   computer on the same network. Substitute your host's IP and port:

   ```bash
   curl --max-time 5 http://192.168.1.20:9727/healthz
   ```

   `{"ok":true,"service":"wrapper-gateway"}` means this network path works.
   It doesn't check pairing or whether a session is shared. If it times
   out, check the address and network before generating more links.

## `gateway log must be private`

Wrapper v0.3.0 doesn't share if other users can read its log file. From
v0.4.0 on, Wrapper corrects the permissions itself, except for a file you set
with `WRAPPER_LOG_FILE`. [Update Wrapper](guides/installation.md#update), or
change the permissions and share again:

```bash
chmod 600 ~/.local/state/wrapper/logs/wrapper.log
```

## Pairing fails

| Symptom | Next step |
| --- | --- |
| No QR code on `wrapper share` | If any device is paired, use `wrapper pair` in a private terminal. Automatic pairing also needs an interactive terminal with `CI` unset or empty. |
| `QR too wide for this terminal` | Use the private link, or widen the terminal and start a fresh pairing. |
| Invalid, expired, or canceled code | Use the newest invitation. Each works once for five minutes. Five wrong codes or a newer pairing window close it. |
| `rate_limited` | Wait a minute before retrying. |
| `unknown computer` | Run `wrapper remote add - --name work` on the connecting computer and paste the full private link when asked. |
| The name already belongs to another gateway | Verify the host before pairing. Choose a different `--name` for a different computer. |

## I can watch but can't type

Check `wrapper devices` on the host. A `viewer` can watch but can't type
unless the host allows it. In the original terminal, `Ctrl+\` then `w`
toggles typing for **all** viewers in that session. The host's `wrapper status`
shows `shared · guest typing` when it's on. [Check roles before enabling it](guides/devices.md).

Even a paired owner can't use the host's share shortcuts from an attached
terminal. To leave that terminal, use `Ctrl+\` then `d`.

## The screen is slow or behind

From v0.5.0 on, a paired device
[skips what it can't show in time](reference/transports.md#slow-and-unreliable-networks)
and reconnects by itself.

- **It falls behind or disconnects under heavy output:** run
  `wrapper --version` on the host and, for `attach --remote`, on the
  connecting computer. Both need v0.5.0. A gateway or session that was already
  running keeps its old version until you restart it. The iPhone and iPad app
  needs version 0.3.0.
- **`reconnecting` stays in the first row:** the host is unreachable.
  [Check the connection](#a-device-cannot-connect). Press `Ctrl+\` then `d`
  to leave. The session keeps running.
- **Typed characters are dimmed:** they're on their way to the host. They turn
  solid when the program shows them.
- **Older lines appear after a moment:** the device fetches them once the
  program is quiet.

## A paired device stopped working

- **The session was unshared or ended:** check the host's `wrapper status`.
  Reshare a running session or start a new one.
- **The device was revoked:** confirm it should still have access before
  pairing it again. If you replaced the host identity, every device needs
  a new pairing.
- **All saved addresses changed:** reconnect once over a known path. If
  none works, [refresh a computer's addresses](guides/remote-share.md#remote-access-away-from-your-network)
  or use a fresh QR code on the phone.
- **A different gateway version is running:** tell connected users before
  running `wrapper gateway stop`. Restart sharing from the updated CLI.
  Stopping the gateway doesn't remove pairings.

## The quick tunnel does not work

`wrapper remote status` distinguishes the saved preference from an active
tunnel. `Remote access: tunnel` alone isn't a working connection. Pair or
share to start the gateway and look for `Tunnel: connected` and an address.

If `cloudflared` is missing, use `wrapper remote on` in an interactive
terminal to consent to the helper download. A tunnel must be able to reach
the gateway over loopback. A bind to only a LAN or VPN IP prevents this.
If your network blocks `trycloudflare.com`, use a
[private network](reference/transports.md#tailscale-and-other-private-networks).

## The gateway port is in use

Two OS users on one host can compete for port `9727`. Choose a free
gateway port before starting a new share:

```bash
WRAPPER_GATEWAY_PORT=9737 wrapper share
```

To keep the change, set [`gateway.port`](configuration/environment.md#change-the-gateway-address).
`wrapper share --port` changes only the session's local attach port.

## Wrapper rejects config.json

Check the [settings file](configuration/environment.md#settings-file) named
in the error. It must be valid JSON and a regular file owned by you, with
no group or other permissions. Check that entries in `gateway.hosts` start
with `ws://` or `wss://` and contain no path. Don't delete the gateway
identity to fix a settings error.

## The window title or hint is missing

Press `Ctrl+\` then `?` or run `wrapper status` in a second terminal.
Wrapper avoids drawing hints over full-screen programs. Check that
`WRAPPER_HUD` isn't `off` and that your terminal shows title updates.

If a shortcut reaches the program instead, release both prefix keys before
pressing the lowercase letter within 1.5 seconds. Check your
[prefix setting](configuration/environment.md#keybinding-prefix).

## Still stuck

Inspect recent gateway diagnostics locally with `wrapper logs --tail 50`.
Use `wrapper logs --follow` while reproducing a connection problem. These
logs don't contain session history.

[Contact support](https://wrapper.sh/support/) with your CLI and viewer
versions, operating systems, connection path, and the smallest steps that
reproduce the problem with test data. Never post pairing links or codes,
QR images, raw logs, environment files, credentials, or terminal content.
[Report security problems privately](configuration/security.md#report-a-vulnerability).
