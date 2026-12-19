# CLI

Run `wrapper --help` or `wrapper <command> --help` for the options of your
installed version. If the help lists `auth`, you are running
[Wrapper Classic](../guides/classic.md#identify-classic).

`wrapper --version` prints the build version. `wrapper license` prints the
source license embedded in that binary, without reading your configuration
or starting a session.

## Sessions

| Command                         | What it does                                              |
| ------------------------------- | --------------------------------------------------------- |
| `wrapper share`                 | Start your shell in a shared session                      |
| `wrapper share -- <command>`    | Start one command in a shared session                     |
| `wrapper share --writable`      | Share with guest typing on                                |
| `wrapper run -- <command>`      | Start one command in a local session                      |
| `wrapper run --share -- <command>` | Start one command shared with paired devices           |
| `wrapper status`                | List sessions on this computer                            |
| `wrapper attach`                | Attach this terminal to a local session                   |
| `wrapper attach --id <id>`      | Attach to a specific local session                        |
| `wrapper attach --port <port>`  | Attach by local port                                      |
| `wrapper notify`                | Ring the session's doorbell                               |
| `wrapper logs --follow`         | Follow the log file                                       |

`wrapper share` starts the gateway if needed. In an interactive terminal, it asks once
whether to allow the Cloudflare quick tunnel, and it shows a pairing QR code if
no device is paired.

## Pairing and devices

| Command                        | What it does                                          |
| ------------------------------ | ----------------------------------------------------- |
| `wrapper pair`                 | Open a 5-minute pairing window for an owner device    |
| `wrapper pair --view-only`     | Open a pairing window for a view-only device          |
| `wrapper pair --uri-only`      | Print just the private link on stdout and wait for pairing |
| `wrapper devices`              | List paired devices                                   |
| `wrapper devices revoke <id>`  | Revoke and disconnect a device (`--yes` skips confirmation) |

## Gateway

| Command                  | What it does                                                    |
| ------------------------ | --------------------------------------------------------------- |
| `wrapper gateway status` | Show whether it runs, its port, addresses, and connected devices |
| `wrapper gateway stop`   | Stop it. Sessions stay shared; the next share starts it again   |
| `wrapper gateway run`    | Internal: run the gateway in the foreground                     |

## Remote access and other computers

| Command                                       | What it does                                              |
| --------------------------------------------- | --------------------------------------------------------- |
| `wrapper remote status`                       | Show the remote access setting and the tunnel address     |
| `wrapper remote on`                           | Allow the Cloudflare quick tunnel                         |
| `wrapper remote off`                          | Use local network, VPN, and configured hosts only         |
| `wrapper remote add '<pairing-link>'`         | Pair this computer with another computer's gateway        |
| `wrapper remote add - --name <name>`          | Read a private link from stdin and give the computer an alias |
| `wrapper attach --remote <name>`              | Attach to a shared session on a paired computer           |
| `wrapper attach --remote <name> --id <id>`    | Attach to a specific shared session there                 |

## Shell integration

| Command                            | What it does                                        |
| ---------------------------------- | --------------------------------------------------- |
| `wrapper install --dry-run`        | Show the line `install` would add to your shell config |
| `wrapper install`                  | Wrap every new interactive shell                     |
| `wrapper install --shell=zsh,bash` | Choose which shells to change                        |
| `wrapper uninstall`                | Remove that line                                     |
| `wrapper init <shell>`             | Print the snippet that `install` adds                |
| `wrapper shell-host`               | Internal: the session host process                   |

## In-session keys

Hold Control and press backslash (`\`), then release both keys. Press the
letter for the action you want. Start each shortcut with `Ctrl+\` again.

| Keys              | Host terminal                     | Attached terminal |
| ----------------- | --------------------------------- | ----------------- |
| `Ctrl+\` `s`      | Share                             |                   |
| `Ctrl+\` `u`      | Unshare                           |                   |
| `Ctrl+\` `w`      | Turn guest typing on or off       |                   |
| `Ctrl+\` `?`      | Show session id, port, and status | Show status       |
| `Ctrl+\` `d`      |                                   | Detach            |
| `Ctrl+\` `Ctrl+\` | Send a literal `Ctrl+\`           |                   |
| `Ctrl+\` `Esc`    | Cancel                            | Cancel            |

## Removed commands

These exist only in [Wrapper Classic](../guides/classic.md), v0.2.4 and earlier:

- `wrapper auth login`, `wrapper auth whoami`, `wrapper auth logout`
- `wrapper telemetry`
- `wrapper attach --relay` and `--code`

Use [`wrapper pair`](../guides/remote-share.md#pair-a-device) and
[`wrapper attach --remote`](../guides/remote-share.md#pair-another-computer)
instead.
