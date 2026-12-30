# Settings and files

Wrapper works without a configuration file. Use an environment variable to
try a change for one command. Put persistent settings in `config.json` on
the computer that needs them.

For example, to try a different shortcut prefix in one local session:

```bash
WRAPPER_PREFIX=ctrl+g wrapper run -- sh
```

Press `Ctrl+g` then `?` in that terminal. A second terminal running
`wrapper attach` still uses its own prefix.

## Directories

Paths belong to the current OS user, including the Linux user inside WSL.

| Kind   | Default                   | Override                  |
| ------ | ------------------------- | ------------------------- |
| State  | `~/.local/state/wrapper/` | `$XDG_STATE_HOME/wrapper` |
| Config | `~/.config/wrapper/`      | `$XDG_CONFIG_HOME/wrapper` |

Only absolute XDG paths override the defaults. [Development mode](#development-mode)
changes the final directory name to `wrapper-dev`. If two terminals appear
to have different sessions, check these settings in both.

| Under config | Purpose |
| --- | --- |
| `config.json` | Optional settings. This is the file to edit. |
| `remotes.json` | Hosts this CLI can connect to, their addresses, keys, and this device's credentials |
| `gateway/identity.json` | This host's gateway identity and private key |
| `gateway/devices.json` | Devices paired to this host, their roles, and token hashes |

| Under state | Purpose |
| --- | --- |
| `sessions-direct.json` | Running sessions, local attach tokens, and sharing flags |
| `gateway.json` | Active gateway process, listener ports, and local control token |
| `gateway.lock` | Prevents a second gateway for this user |
| `logs/wrapper.log` | Gateway diagnostics in normal mode |

Keep these files private. Don't check them into a repository or copy them
to another device. Deleting `gateway/` from the config directory discards
your host identity and pairings. [Revoke one device](../guides/devices.md#revoke-a-device)
instead of editing its files.

## Settings file

Edit `~/.config/wrapper/config.json` unless you use the overrides above.
Use a regular file owned by your user with mode `0600` in a private `0700`
directory. Wrapper rejects symlinks and files accessible to other users.
If you create the file yourself, check its permissions after saving.

All keys are optional. For example, to use `Ctrl+g` and skip the tunnel
prompt while keeping direct connections:

```json
{
  "prefix": "ctrl+g",
  "remote": "off"
}
```

| Key | Default | Accepted values |
| --- | --- | --- |
| `prefix` | `ctrl+\` | A [control key](#keybinding-prefix) |
| `remote` | `ask` | `ask` on the first interactive share, `off` for direct paths only, or `tunnel` |
| `push` | `on` | `off` sends no [notifications](../guides/ai-coding.md#get-a-notification-on-your-phone) from this computer. An `https://` address uses your own relay |
| `gateway.port` | `9727` | An integer from 1 to 65535 |
| `gateway.bind` | `0.0.0.0` | The IP address to listen on |
| `gateway.hosts` | `[]` | Extra `ws://` or `wss://` addresses to offer devices |

Use `wrapper remote on` or `wrapper remote off` to change the tunnel
setting. These commands save the preference and apply it to a running
gateway. Editing JSON alone won't install the optional tunnel helper.

### Change the gateway address

`bind` chooses a local interface. `hosts` advertises addresses clients can
reach. These are different settings. For example, to advertise a private
hostname and use a different gateway port, merge this object into your
settings, replacing the example hostname:

```json
{
  "gateway": {
    "port": 9737,
    "hosts": ["ws://devbox.example.internal:9737"]
  }
}
```

Use a scheme, hostname or IP address, and optional port. Omit credentials,
paths, queries, and fragments. See [Networks and tunnels](../reference/transports.md)
for iOS and tunnel requirements.

The gateway reads its configuration at startup. To apply changes, warn
connected users, run `wrapper gateway stop`, then press `Ctrl+\` then `s`
in the host session to restart sharing. Check `wrapper gateway status`.
Stopping the gateway disconnects viewers but preserves share flags. A device
that can no longer reach any saved address needs a fresh pairing link.

## Environment variables

Export these in your shell or prefix the command. Wrapper doesn't load a
project `.env` file. `WRAPPER_PREFIX` and `WRAPPER_GATEWAY_PORT` take
precedence over the matching settings. Set gateway variables in the process
that starts the gateway.

| Variable | Effect |
| --- | --- |
| `WRAPPER_ENV` | `development` or `test` selects isolated paths and development defaults. |
| `WRAPPER_GATEWAY_PORT` | Overrides `gateway.port`, not the local `--port` for a session. |
| `WRAPPER_PREFIX` | Changes the shortcut prefix for this host or attached terminal. |
| `WRAPPER_HUD` | `off` disables Wrapper's terminal title updates. Default: on. |
| `WRAPPER_NOTIFY` | `off` disables the host's desktop [doorbell](../guides/local-attach.md#doorbell). Default: on. |
| `WRAPPER_PUSH` | Overrides `push`: `off`, `on`, or the address of another relay. |
| `WRAPPER_LOG` | Gateway level: `off`, `error`, `warn` (default), `info`, or `debug`. |
| `WRAPPER_LOG_FILE` | Custom path for the gateway and `wrapper logs`. Use a private file in an existing directory. |
| `WRAPPER_DISABLE` | Set to `1` before shell startup to skip [automatic wrapping](../guides/installation.md#optional-wrap-every-new-terminal). |
| `NO_COLOR` | Suppresses color in CLI output. |
| `CI` | A nonempty value disables interactive prompts and automatic first-device pairing. |

Wrapper sets `WRAPPER_WRAPPED` and `WRAPPER_NESTING_GUARD` in the child
process. Leave these unset in your own profile. For download variables,
see [Install script](../guides/installation.md#install-script).

## Keybinding prefix

The default is `Ctrl+\` (write `"ctrl+\\"` in JSON). `ctrl+g`, `^G`,
and `0x07` all choose `Ctrl+g`. Wrapper ignores invalid prefixes and
reserved keys, including `Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, Tab, Enter, and
Esc. It falls back to the next valid setting or the default.

Start a new host or reattach to pick up a change. The [second keys](../reference/cli.md#in-session-keys)
stay the same.

## Development mode

`WRAPPER_ENV=development` and `WRAPPER_ENV=test` use `wrapper-dev`
directories, port `9728` by default, and `info` logging to `logs/debug.log`.
`wrapper install` and `wrapper uninstall` target files under
`<state>/fake-rc/`. Set the same mode for every related command, including
`status`, `attach`, and `gateway stop`.

This separates Wrapper's data, not the files your commands can access.
See [Build from source](../development/setup.md) for an isolated CLI check.
