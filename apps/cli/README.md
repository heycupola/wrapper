# `@repo/cli` - Wrapper CLI

Wrapper runs your shell (or one command) inside a PTY and serves that session
on a local WebSocket. Other terminals on the same machine can attach to it.

Wrapper has no accounts and no hosted services. It does not log in, does not
collect telemetry, and does not connect to the internet. Session state lives
in files on your machine.

`wrapper install` is optional. It patches your shell config so every new
terminal is wrapped. `wrapper share` and `wrapper run` work without it.

## Commands

```bash
wrapper share                 # wrap $SHELL and mark the session shared
wrapper share -- htop         # wrap one command and share it
wrapper run -- claude         # wrap one command, not shared
wrapper status                # list sessions on this machine
wrapper attach                # attach this terminal to a session
wrapper attach --id <id>      # attach to a specific session
wrapper attach --port <port>  # attach by local port
wrapper notify                # ring the session's doorbell
wrapper logs --follow         # tail the log file
```

Wrap every new terminal (optional):

```bash
wrapper install --dry-run
wrapper install
wrapper install --shell=zsh,bash
wrapper uninstall
wrapper init <shell>          # print the snippet that install adds
```

`wrapper shell-host` is the host process itself. `wrapper init` and
`wrapper install` start it for you.

## Sharing

A session is either local or shared. Sharing is a flag on the session's entry
in the session registry (`sessions.json`). A shared session is open to paired
devices. Pairing and the gateway that serves paired devices are specified in
[`packages/protocol/GATEWAY.md`](../../packages/protocol/GATEWAY.md); until the
gateway ships, sharing changes the registry and nothing else.

- `Ctrl+\` `s` shares the session. `wrapper share` shares it from the start.
- `Ctrl+\` `u` unshares it. Unsharing also turns guest typing off.
- `Ctrl+\` `w` toggles guest typing. With guest typing off, view-only devices
  can watch but not type. `--writable` starts shares with guest typing on.

All sharing goes through `share/controller.ts`. The host never edits the
registry's share fields directly.

## In-session keys

The prefix is `Ctrl+\` by default. Set `WRAPPER_PREFIX` or `prefix` in
`~/.config/wrapper/config.json` to change it.

In the host terminal:

| Keys              | Action                       |
| ----------------- | ---------------------------- |
| `Ctrl+\` `s`      | share                        |
| `Ctrl+\` `u`      | unshare                      |
| `Ctrl+\` `w`      | turn guest typing on or off  |
| `Ctrl+\` `?`      | show session id, port, share |
| `Ctrl+\` `Ctrl+\` | send a literal `Ctrl+\`      |
| `Ctrl+\` `Esc`    | cancel                       |

In an attached terminal:

| Keys         | Action                                |
| ------------ | ------------------------------------- |
| `Ctrl+\` `d` | detach (the session keeps running)    |
| `Ctrl+\` `?` | show session id, connection, and port |

Wrapper prints a one-line controls hint at the first idle prompt. The window
title shows the role, short session id, and `local` or `shared`. Pressing the
prefix turns the title into a short controls menu. Set `WRAPPER_HUD=off` to
turn title updates off.

Wrapper does not reserve a row inside the terminal, because a fixed status bar
conflicts with full-screen programs such as Vim, `less`, `htop`, and tmux.

## How it works

```mermaid
flowchart TD
  terminal[TerminalEmulator]
  outerShell[OuterShellRc]
  shellHost[WrapperShellHost]
  pty[PtySession]
  wsServer[LocalWsServer127001]
  registry[SessionRegistry]
  attach[AttachClient]

  terminal --> outerShell
  outerShell -->|"exec wrapper shell-host"| shellHost
  shellHost --> pty
  shellHost --> wsServer
  shellHost --> registry
  attach --> wsServer
  wsServer --> pty
  pty --> wsServer
  wsServer --> attach
```

`commands/shell-host.ts` runs one session:

1. Creates a session id and a random local token.
2. Starts the PTY (`pty/session.ts`).
3. Starts the WebSocket server on `127.0.0.1` (`server/local.ts`).
4. Adds the session to the registry (`registry/sessions.ts`).
5. Attaches its own terminal through the same client other viewers use
   (`client/attach-client.ts`), with the prefix-key filter in front of stdin.
6. On exit, stops the server, kills the PTY, and removes the registry entry.

`commands/attach.ts` finds a session in the registry (by `--id`, `--port`, the
only live session, or a picker) and connects with that session's token.
Detaching closes only the viewer.

Messages use the `@repo/protocol` schema: `session.opened`, `input`, `resize`,
`output`, `session.closed`, `error`, and `viewer.caps`.

The PTY is sized to the smallest cols and rows across every connected display,
the host terminal included. A large viewer never grows the PTY past the host
window.

`WRAPPER_WRAPPED=1` stops the inner shell from wrapping itself again.
`WRAPPER_NESTING_GUARD=1` stops a nested `shell-host` loop.

### Doorbell

When the wrapped program rings the terminal bell, the host shows a desktop
notification (macOS `osascript`, Linux `notify-send`). The host skips it while
you are typing and sends at most one every 30 seconds. `wrapper notify` rings
the bell on purpose, for example `make; wrapper notify`. Set
`WRAPPER_NOTIFY=off` to turn this off.

### Local attach security

The WebSocket server listens only on `127.0.0.1`, but any local process can
reach that address. Each session therefore has a 256-bit token. The token is
stored only in the registry file (mode `0600`, in a `0700` directory), and the
server rejects connections without `?token=<token>`. Only you and root can read
the registry. The token is redacted from logs.

## Files

| Path                                   | Contents                        |
| -------------------------------------- | ------------------------------- |
| `~/.local/state/wrapper/sessions.json` | session registry (mode `0600`)  |
| `~/.local/state/wrapper/logs/`         | log files                       |
| `~/.config/wrapper/config.json`        | optional settings (e.g. prefix) |

`XDG_STATE_HOME` and `XDG_CONFIG_HOME` are respected. With
`NODE_ENV=development` every path uses `wrapper-dev` instead of `wrapper`.

## Environment variables

| Variable           | Description                                | Default                 |
| ------------------ | ------------------------------------------ | ----------------------- |
| `NODE_ENV`         | `development`/`test` selects the dev paths | unset (production)      |
| `CI`               | CI mode                                    | unset                   |
| `WRAPPER_LOG`      | `debug`, `info`, `warn`, `error`, or `off` | dev `info`, prod `warn` |
| `WRAPPER_LOG_FILE` | log file path                              | platform default        |
| `WRAPPER_HUD`      | window-title HUD; `off` disables           | on                      |
| `WRAPPER_NOTIFY`   | doorbell notification; `off` disables      | on                      |
| `WRAPPER_PREFIX`   | in-session prefix, e.g. `ctrl+\`, `ctrl+g` | `Ctrl+\`                |
| `WRAPPER_DISABLE`  | skip wrapping in one terminal              | unset                   |
| `WRAPPER_WRAPPED`  | set by `shell-host` for the inner shell    | unset                   |

## Debugging

1. Start a session: `wrapper share`, or `bun run dev:host` from this directory.
2. In another terminal, run `wrapper status` and check the id, pid, and port.
3. Run `wrapper attach`, type a command, and check that both terminals show it.
4. If something fails, run `wrapper logs --follow`.

## Source map

```text
index.ts                 commander entry point
commands/
  shell-host.ts          host process for one session
  attach.ts              attach to a local session
  share.ts, run.ts       wrap a shell or command
  install.ts, uninstall.ts, init.ts
  notify.ts, status.ts, logs.ts
share/
  controller.ts          share, unshare, guest typing (the only sharing seam)
client/
  attach-client.ts       WebSocket client and terminal bridge
server/
  local.ts               loopback WebSocket server for one PTY
pty/
  session.ts             PTY lifecycle, size consensus, replay buffer
registry/
  sessions.ts            session registry (sessions.json)
shell/
  detect.ts, rc-edit.ts  shell detection and rc patching
  prefix.ts              prefix-key parser
  doorbell.ts            bell detection
  terminal-responses.ts  filters terminal query responses from input
util/
  env.ts, paths.ts       runtime flags and file locations
  feedback.ts            window title, inline messages, notifications
  prefix-config.ts       prefix key setting
  signals.ts             shutdown on signals
  ui.ts                  output helpers
```

## Requirements

- Bun 1.3.5 or later to run from source; release builds are standalone.
- macOS or Linux with a POSIX shell.

`@repo/terminal` runs the PTY in Bun with the committed `wrapper-pty-helper`
binaries instead of `node-pty`.
