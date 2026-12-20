# Troubleshooting

Start with these commands. They print no secrets:

```bash
wrapper --version
wrapper status
wrapper gateway status
wrapper logs --follow
```

## `wrapper: command not found`

1. Open a new terminal. The installer adds `~/.wrapper/bin` to `PATH` in your
   shell profile, and that only applies to new shells.
2. Check that the binary exists: `ls ~/.wrapper/bin/wrapper`. With
   `cargo install` it is `~/.cargo/bin/wrapper`; with a package,
   `/usr/bin/wrapper`.
3. If you set `WRAPPER_INSTALL_DIR`, add `<dir>/bin` to `PATH` yourself.

## `wrapper --version` shows an old version

Another copy is earlier on your `PATH`, often an older Homebrew or manual
install.

1. Run `which -a wrapper`. The first path is the one that runs.
2. Remove the copy you do not want, or reinstall with your usual method.

Previews can show the same version as Classic. If `wrapper --help` lists
`auth`, the copy that runs is [Wrapper Classic](guides/classic.md#identify-classic).

## A command from an old guide fails

`wrapper auth`, `wrapper telemetry`, `wrapper attach --relay`, and `--code`
exist only in [Wrapper Classic](guides/classic.md). See
[Upgrading from 0.2](guides/installation.md#upgrading-from-02).

## No sessions listed

1. Start one: `wrapper share`.
2. If you expected every terminal to be wrapped, run `wrapper install` once,
   open a new terminal, and check that `WRAPPER_DISABLE` is not set.

## Local attach is refused

1. Run `wrapper status` and attach by id: `wrapper attach --id <id>`.
2. Make sure you are the same user that started the session. Other users cannot
   read your session registry.
3. Check `wrapper logs --follow`.

## A device cannot connect

1. Check that the session is shared: `wrapper status`. Share it with
   `Ctrl+\` then `s`.
2. Check that the gateway runs and has addresses: `wrapper gateway status`.
3. Test the path from another computer on the same network, using an address
   from step 2:

   ```bash
   curl http://192.168.1.20:9727/healthz
   ```

   A working gateway answers `{"ok":true,"service":"wrapper-gateway"}`. No
   answer means the network or a firewall blocks the path.
4. On macOS, allow incoming connections for `wrapper` if the firewall asks.
5. Guest Wi-Fi and "client isolation" block devices from reaching each other.
   Use another network or Tailscale.
6. On a server, check that your firewall and `gateway.bind` allow the address
   the device uses.

## Pairing fails

| Message or symptom | Cause                                        | Fix                          |
| ------------------ | -------------------------------------------- | ---------------------------- |
| Invalid code       | The code was wrong, already used, or no window is open | Run `wrapper pair` again |
| Expired code       | More than 5 minutes passed                   | Run `wrapper pair` again     |
| Rate limited       | Too many attempts in one minute              | Wait a minute, then retry    |
| Nothing happens    | The device cannot reach any address in the code | See [A device cannot connect](#a-device-cannot-connect) |

After 5 wrong codes, the window closes. Open a new one.

## A paired device stopped working

- **Revoked:** you or someone at the computer ran `wrapper devices revoke`.
  Pair again.
- **Gateway key deleted:** if `<config>/gateway/` was removed, the computer
  has a new identity. Pair every device again.
- **Tunnel address changed:** the quick tunnel address changes whenever the
  gateway restarts. Connect once over the local network or Tailscale, or pair
  again, so the device learns the new address.

## The quick tunnel does not work

1. `wrapper remote status` shows whether the tunnel is on and its address.
2. Check that `cloudflared` is installed, or let Wrapper install it when it
   asks.
3. Some networks or DNS resolvers cannot resolve `trycloudflare.com`. Try
   another network, or use Tailscale.
4. Quick tunnels have no uptime guarantee. If Cloudflare is unavailable,
   Wrapper cannot fix it.

## The gateway port is in use

Another program uses port `9727`. Pick another port:

```bash
WRAPPER_GATEWAY_PORT=9737 wrapper share
```

Or set `gateway.port` in `config.json`. Paired devices learn the new address
the next time they connect over a path that still works; otherwise pair again.

## The window title or hint is missing

Wrapper shows status in the terminal title. If your terminal hides titles,
press `Ctrl+\` then `?` for a status line. Check that `WRAPPER_HUD` is not
`off`.

## Still stuck

Open an issue on [GitHub](https://github.com/heycupola/wrapper/issues) with
your version, operating system, and the steps to reproduce. Remove tokens,
pairing codes, pairing links, IP addresses you consider private, and terminal
content first.
