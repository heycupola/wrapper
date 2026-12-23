<!-- title: Share one terminal between two windows -->
<!-- description: Open the same live shell in two terminal windows on one computer. No pairing, network connection, or account needed. -->

# Attach on the same computer

Try Wrapper with two terminal windows and no second device. Both windows
control one shell, including its working directory and running programs.
This exercise needs no network connection, pairing, or tunnel.

## Start a session

[Install the CLI](installation.md). Use two plain terminals for this exercise.
If you [wrap new shells automatically](installation.md#optional-wrap-every-new-terminal),
set `WRAPPER_DISABLE=1` in the terminal profile before opening them.

In **window A**, start a local shell:

```bash
wrapper run -- sh
```

This window is the **host terminal**. Keep it open. At the new prompt,
set a variable in that shell:

```sh
project=orchard
```

## Attach

In **window B**, under the same user account, run:

```bash
wrapper status
wrapper attach
```

If there's one session, Wrapper opens it. If there are several, choose
window A's session by number. Now type this in window B:

```sh
echo "$project"
```

Both windows show `orchard`. Window B didn't start another shell or copy
the variable. Its keystrokes went to window A's shell.

To select a session directly, use `wrapper attach --id <session-id>` or
`wrapper attach --port <port>` with a value from `wrapper status`. The port
is the session's local port, not the network gateway port.

## Detach or finish

In window B, press `Ctrl+\` then `d`. You're back at window B's original
prompt. Run `wrapper attach` to return. When you're finished, type `exit`
at window A's shell prompt. All attached windows disconnect.

While attached, the shell fits the smallest row and column counts across
the host and viewers. If the output suddenly wraps, enlarge or detach the
smaller window. The terminal grows back to fit the remaining windows.

## Share later

Press `Ctrl+\` then `s` in window A to make this session available to paired
devices. If you haven't paired a device, run `wrapper pair` in a separate,
private terminal. Follow the steps for [another computer](remote-share.md)
or an [iPhone or iPad](mobile-viewer.md).

New viewers can see recent output from **before** you shared. If you worked
with sensitive data, start a fresh session instead.

## In-session keys

Hold **Control** and press **backslash** (`\`, not `/`). Release both, then
press the second key within 1.5 seconds. On a Mac, use Control, not Command.

| Where | After `Ctrl+\` | Action |
| --- | --- | --- |
| Host | `s` / `u` | Share / stop sharing |
| Host | `w` | Toggle typing for [view-only devices](devices.md) |
| Attached terminal | `d` | Detach this viewer |
| Either | `?` | Check the session or viewer status |
| Either | `Esc` | Cancel the shortcut |
| Either | `Ctrl+\` | Send the literal prefix to the program |

See [all shortcuts](../reference/cli.md#in-session-keys) or
[change the prefix](../configuration/environment.md#keybinding-prefix).

## How local access is protected

Local attach uses `127.0.0.1` and a private token from your user's session
registry. It works for both local and shared sessions, even with the gateway
stopped. Treat other programs running as your user as trusted: they can
read the same registry. See [Security and privacy](../configuration/security.md).

## Doorbell

To ring the terminal bell after a long job, run this **inside** a wrapped
shell in a project with a `test` target:

```bash
make test; wrapper notify
```

The host can show a desktop notification via `osascript` on macOS or
`notify-send` on Linux. Wrapper skips bells within five seconds of host input
and sends at most one notification every 30 seconds. It doesn't send a push
notification to your phone. Start the session with `WRAPPER_NOTIFY=off` to
disable desktop bell notifications.

## Common problems

`wrapper attach` only sees running Wrapper sessions. A command like
`wrapper run -- pwd` finishes before you can join it. To inspect a short
command's output together, run it in a wrapped shell that stays open.
[Check local session visibility](../troubleshooting.md#no-sessions-listed)
if you still don't see the shell.
