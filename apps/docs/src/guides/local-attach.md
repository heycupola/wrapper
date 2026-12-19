# Local attach

Local attach opens a live session from a second terminal on the same computer.
The connection stays on `127.0.0.1` and never leaves the machine. It works
whether or not the session is shared.

## Start a session

Any of these starts a session host:

```bash
wrapper share            # your shell, shared with paired devices
wrapper run -- claude    # one command, not shared
wrapper share -- htop    # one command, shared
```

If you ran `wrapper install`, every new terminal is already a session.

The terminal where the session started is the **host terminal**. It talks to
the shell directly, so typing there has no extra network hop.

## Attach

```bash
wrapper status            # list sessions on this computer
wrapper attach            # pick a session, or join the only one
wrapper attach --id <id>  # join a specific session
wrapper attach --port <port>
```

Press `Ctrl+\` then `d` to detach. The session keeps running. It ends when its
shell or command exits.

The terminal size follows the smallest connected display, the host terminal
included. A large window never grows the session past the host window.

## In-session keys

The prefix is `Ctrl+\`. Hold **Control**, press **backslash** (`\`, not `/`),
then release both keys before pressing the letter. On a Mac, use Control,
not Command. For example, `Ctrl+\` then `s` shares the current session.

| Keys              | Host terminal                     | Attached terminal |
| ----------------- | --------------------------------- | ----------------- |
| `Ctrl+\` `s`      | Share                             |                   |
| `Ctrl+\` `u`      | Unshare                           |                   |
| `Ctrl+\` `w`      | Turn guest typing on or off       |                   |
| `Ctrl+\` `?`      | Show session id, port, and status | Show status       |
| `Ctrl+\` `d`      |                                   | Detach            |
| `Ctrl+\` `Ctrl+\` | Send a literal `Ctrl+\`           |                   |
| `Ctrl+\` `Esc`    | Cancel                            | Cancel            |

Change the prefix with `WRAPPER_PREFIX` or `prefix` in `config.json`. See
[Configuration](../configuration/environment.md#keybinding-prefix).

Wrapper prints a one-line hint at the first idle prompt and shows its status in
the window title. It never reserves a row on screen, so full-screen programs
such as Vim, `less`, `htop`, and tmux work as usual.

## How local access is protected

- The session listens only on `127.0.0.1`.
- Each session has its own random 256-bit token.
- The token is stored only in the session registry, `sessions-direct.json`, with mode
  `0600` inside a `0700` directory.
- A connection without the right token is refused before it reaches the shell.

Only your user account and root can read the registry. Any program running as
your user is inside this trust boundary. See
[Security and privacy](../configuration/security.md).

## Doorbell

When the program in a session rings the terminal bell, the host shows a desktop
notification (`osascript` on macOS, `notify-send` on Linux). It skips the
notification while you are typing and sends at most one every 30 seconds.
`wrapper notify` rings it on purpose:

```bash
make test; wrapper notify
```

Set `WRAPPER_NOTIFY=off` to turn it off.

## Common problems

| Symptom                    | Likely cause                 | Fix                                         |
| -------------------------- | ---------------------------- | ------------------------------------------- |
| No sessions listed         | No session is running        | Start one with `wrapper share`              |
| Access denied              | Wrong port or stale entry    | Use `wrapper attach --id` from `wrapper status` |
| Attach connects, then ends | The session just exited      | Start a new session                         |
| Need a plain shell         | `wrapper install` wraps all  | Run `WRAPPER_DISABLE=1 zsh`                 |

For more detail, run `wrapper logs --follow`.
