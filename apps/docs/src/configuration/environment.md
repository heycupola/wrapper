# Configuration and environment

Wrapper works without configuration. This page lists the files it uses, the
optional settings file, and the environment variables it reads.

## Directories

Wrapper follows the XDG base directory layout.

| Kind   | Default                   | Override                  |
| ------ | ------------------------- | ------------------------- |
| State  | `~/.local/state/wrapper/` | `$XDG_STATE_HOME/wrapper` |
| Config | `~/.config/wrapper/`      | `$XDG_CONFIG_HOME/wrapper` |

`XDG_STATE_HOME` and `XDG_CONFIG_HOME` must be absolute paths. With
`WRAPPER_ENV=development`, every path uses `wrapper-dev` instead of `wrapper`,
so a development build never touches a real installation.

| File                                | Contents                                                      |
| ----------------------------------- | ------------------------------------------------------------- |
| `<state>/sessions-direct.json`      | Session registry: live sessions, local tokens, share flags     |
| `<state>/gateway.json`              | Running gateway: process id, ports, local control token        |
| `<state>/gateway.lock`              | Stops a second gateway from starting                           |
| `<state>/logs/`                     | Log files                                                      |
| `<config>/config.json`              | Optional settings (below)                                      |
| `<config>/remotes.json`             | Other computers paired with this CLI, their addresses and device credentials |
| `<config>/gateway/identity.json`    | Gateway key pair and name. Created once, never rotated by itself |
| `<config>/gateway/devices.json`     | Paired devices. Stores only a hash of each device token        |

Wrapper creates these files with mode `0600` in directories with mode `0700`. It
refuses to read them if another user can read or write them.

Deleting `<config>/gateway/` removes every pairing and gives the computer a new
gateway key. Every device must pair again.

## Settings file

`<config>/config.json` is optional. Every key is optional.

```json
{
  "prefix": "ctrl+\\",
  "remote": "ask",
  "gateway": {
    "port": 9727,
    "bind": "0.0.0.0",
    "hosts": ["ws://devbox.example.internal:9727"]
  }
}
```

| Key             | Values                         | Default   | Meaning                                                        |
| --------------- | ------------------------------ | --------- | -------------------------------------------------------------- |
| `prefix`        | See [prefix](#keybinding-prefix) | `ctrl+\` | In-session prefix key                                           |
| `remote`        | `"ask"`, `"tunnel"`, `"off"`   | `"ask"`   | Cloudflare quick tunnel. `ask` asks on the first `wrapper share` |
| `gateway.port`  | Port number                    | `9727`    | Gateway port                                                    |
| `gateway.bind`  | IP address                     | `0.0.0.0` | Interface the gateway listens on                                |
| `gateway.hosts` | List of `ws://` or `wss://` addresses | empty | Extra addresses offered to devices, such as a VPN name    |

`wrapper remote on` and `wrapper remote off` write the `remote` key for you.

An address in `gateway.hosts` has a scheme (`ws` or `wss`), a host, and an
optional port. It has no path, query, or user name.

## Environment variables

Environment variables override the settings file.

| Variable               | Meaning                                                         | Default                    |
| ---------------------- | --------------------------------------------------------------- | -------------------------- |
| `WRAPPER_ENV`          | `development` or `test` selects the `wrapper-dev` paths and port | unset (normal use)         |
| `WRAPPER_GATEWAY_PORT` | Gateway port                                                    | `9727`, or `9728` in development |
| `WRAPPER_PREFIX`       | In-session prefix key                                           | `ctrl+\`                   |
| `WRAPPER_HUD`          | `off` stops window-title updates                                | on                         |
| `WRAPPER_NOTIFY`       | `off` stops doorbell notifications                              | on                         |
| `WRAPPER_LOG`          | `debug`, `info`, `warn`, `error`, or `off`                      | `warn`, or `info` in development |
| `WRAPPER_LOG_FILE`     | Log file path                                                   | under `<state>/logs/`      |
| `WRAPPER_DISABLE`      | Set in one shell to skip the `wrapper install` wrapping         | unset                      |
| `WRAPPER_WRAPPED`      | Set by Wrapper inside a session so it does not wrap itself again. Do not set it. | unset |
| `NO_COLOR`             | Turns off colored output                                        | unset                      |

Installer variables are listed in [Installation](../guides/installation.md#install-script).

## Keybinding prefix

The prefix defaults to `Ctrl+\`.

```bash
WRAPPER_PREFIX=ctrl+g wrapper share
```

```json
{ "prefix": "ctrl+g" }
```

Accepted forms: `ctrl+g`, `ctrl+\`, `^G`, and `0x1c`. Keys the shell needs are
refused: `Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, Enter, Tab, and Esc. The command letters
after the prefix (`s`, `u`, `w`, `d`, `?`) do not change.

## Development mode

`WRAPPER_ENV=development` keeps a development build apart from your real
installation:

- state and config live in `wrapper-dev` directories;
- the gateway uses port `9728`;
- `wrapper install` and `wrapper uninstall` edit a test file under the
  development state directory, not your shell config;
- logging defaults to `info`.

See [Build from source](../development/setup.md). The same mode lets you
[try the local-first CLI next to Classic](../guides/classic.md#try-the-local-first-cli-next-to-classic).
