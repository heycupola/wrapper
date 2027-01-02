# Commands and shortcuts

This reference covers the local-first `wrapper` CLI, starting with v0.3.0.
Run `wrapper --version` to check your copy, `wrapper --help` for its
commands, or `wrapper attach --help` for one command's options. Replace
values in angle brackets with your own values, without the brackets.

## Sessions

### Start a shell or command

| On the host | What starts | When it ends |
| --- | --- | --- |
| `wrapper share` | Your interactive shell, shared | The shell exits |
| `wrapper share -- claude` | One shared program | The program exits |
| `wrapper run -- sh` | A local shell | The shell exits |
| `wrapper run --share -- codex` | One shared program | The program exits |

`run` requires a command and starts locally unless you pass `--share`.
`share` without a command uses `$SHELL`, falling back to `/bin/sh`.
Put Wrapper options **before** `--` and the program and its arguments
after it.

- `-p, --port <port>` sets the session's local attach port on `127.0.0.1`.
  The default is a free port. This does not change the gateway port.
- `--writable` lets all view-only devices type when the session is shared,
  including when you share it again. Owners can already type.

On first interactive share, Wrapper asks whether to allow a temporary
tunnel. With no paired devices, it waits for the first owner pairing
before launching the program. In a noninteractive run there's no automatic
pairing prompt. Use `wrapper pair` separately.

### List sessions

`wrapper status` lists the current user's running sessions **on this
computer**. Each row shows the full session ID, local port, sharing state,
shell or command, and starting directory.

| State | Who can attach |
| --- | --- |
| `local` | Your local user |
| `shared` | Your local user and paired devices. Only owners and local users can type. |
| `shared · guest typing` | The same devices, all with typing enabled |

For scripts, use [`wrapper status --json`](#json-output).

`shared` describes permission. Check `wrapper gateway status` separately
for reachability.

### See what waits

From v0.7.0 on, `wrapper waiting` lists the sessions in which
[an agent waits for you](../guides/ai-coding.md#see-which-agent-waits), on this
computer and on every computer that it is [paired with](#remote-access-and-other-computers). The
longest wait comes first. A computer that can't be reached is named on standard
error.

For scripts, use [`wrapper waiting --json`](#json-output).

### Attach

| Command | Selection |
| --- | --- |
| `wrapper attach` | A [local session](../guides/local-attach.md) on this computer |
| `wrapper attach -i <id>` | Local session by full ID (`--id`) |
| `wrapper attach -p <port>` | Local session by port (`--port`) |
| `wrapper attach --remote work` | A shared session on the paired host named `work` |
| `wrapper attach --remote work --id <id>` | One shared session by its ID on `work` |

With no selector, Wrapper joins the only session or asks you to choose by
number. With multiple sessions and no interactive prompt, supply `--id`.
`--port` can't be combined with `--id` or `--remote`.

To leave without ending the program, use `Ctrl+\` then `d` in the attached
terminal. The original host terminal must stay open.

From v0.5.0 on, `attach --remote` survives a dropped connection. It says
`reconnecting` in the first row, tries again for as long as the terminal is
open, and goes on with the current screen. See
[Slow and unreliable networks](transports.md#slow-and-unreliable-networks).

### Ring the terminal bell

`wrapper notify` writes a bell inside a wrapped terminal. The host can show
a [desktop notification](../guides/local-attach.md#doorbell). Outside a
wrapped terminal the command exits with status `2`.

From v0.5.0 on, a program can also say that it waits for you:

- `wrapper notify --state waiting` marks the session. Version 0.3.0 of the
  mobile app shows **Waiting for you** in the list, and `wrapper status --json` has
  `"waiting": true`. From v0.6.0 on, a phone that asked for
  [notifications](../guides/ai-coding.md#get-a-notification-on-your-phone)
  and isn't connected gets one.
- `wrapper notify --state working` takes the mark away. So does typing into
  the session.

From v0.6.0 on, `wrapper setup claude` adds the two hooks that call these to
Claude Code's `settings.json`, and `wrapper setup claude --remove` takes them
out. Nothing else in that file changes. See
[which agent waits](../guides/ai-coding.md#see-which-agent-waits).

## Pairing and devices

Run these commands in a private terminal on the **host**.

| Command | Effect |
| --- | --- |
| `wrapper pair` | Show a one-use QR code and link for an owner. Wait up to five minutes. |
| `wrapper pair --view-only` | Pair a viewer instead of an owner. |
| `wrapper pair --uri-only` | Print only the private link to stdout and still wait for pairing. Can combine with `--view-only`. |
| `wrapper devices` | List device IDs, names, platforms, roles, connection state, and last use. `notifications` marks a device that asked for them. |
| `wrapper devices revoke <id>` | Disconnect and remove the device with this `dev_…` ID. `-y` or `--yes` skips confirmation. |

Pairing doesn't share a session. It grants a device access to **all**
shared sessions on that host until revoked. See [Devices and guests](../guides/devices.md).

## Remote access and other computers

On the **connecting computer**, read the private link from standard input:

```bash
wrapper remote add - --name work
```

`--name` sets a local alias. Omit it to use the host's name. Prefer `-` to
a link argument so the credential stays out of shell history and process
listings. After pairing, use `wrapper attach --remote work`. See
[Pair another computer](../guides/remote-share.md#pair-another-computer).

From v0.4.0 on, you can also manage the computers you've paired with:

- `wrapper remote list` shows their names and last known addresses.
- `wrapper remote remove <name>` forgets one and deletes the credential saved
  here. `-y` or `--yes` skips confirmation. The host keeps listing this
  computer until you run the `wrapper devices revoke` command it prints there.

The other `remote` commands control the optional [Cloudflare tunnel](transports.md#cloudflare-quick-tunnel)
on the **host**:

- `wrapper remote status` shows the saved preference and, if running, the
  tunnel status and current address.
- `wrapper remote on` asks for consent, installs the helper if necessary,
  and enables the tunnel while the gateway runs.
- `wrapper remote off` disables the tunnel. LAN, VPN, and configured
  addresses still work.

## Gateway

`wrapper gateway status` shows the listening port, addresses, pairing and
connection counts, connected devices, and tunnel state.

`wrapper gateway stop` disconnects remote devices without killing sessions,
clearing their share flags, or revoking devices. Sharing or pairing restarts
the gateway. There's no separate startup step.

`wrapper logs` prints the last 200 lines of local gateway diagnostics, not
terminal history. Use `-n` or `--tail` to change the count and `-f` or
`--follow` to keep reading:

```bash
wrapper logs --tail 50 --follow
```

Press `Ctrl+C` to stop following. See [Troubleshooting](../troubleshooting.md)
for what to check first.

## Shell integration

`wrapper install` adds a managed startup block for new interactive shells.
`wrapper uninstall` removes managed blocks, not the binary. Both support:

| Option | Effect |
| --- | --- |
| `--dry-run` | Preview changes without editing profiles. |
| `-s, --shell zsh,bash` | Choose a comma-separated list of `bash`, `zsh`, or `fish`. |
| `--all` | Select all detected supported shells. |
| `-i, --interactive` | Ask which shells to include. |
| `-y, --yes` | Apply the displayed changes without the final confirmation. |

Choose only one of `--shell`, `--all`, and `--interactive`. By default,
installation follows `$SHELL`. Uninstallation also checks existing supported
profiles. `wrapper init <shell>` prints the startup snippet without editing a
file. See [automatic wrapping](../guides/installation.md#optional-wrap-every-new-terminal).

## Tab completion

From v0.4.0 on, `wrapper completions <shell>` prints a completion script for
`bash`, `zsh`, or `fish`. Load it from your shell's profile:

```bash
# ~/.bashrc
eval "$(wrapper completions bash)"

# ~/.zshrc, after compinit
source <(wrapper completions zsh)
```

For fish, save the script, and save it again after an update:

```bash
mkdir -p ~/.config/fish/completions
wrapper completions fish > ~/.config/fish/completions/wrapper.fish
```

## JSON output

From v0.4.0 on, `wrapper status`, `wrapper devices`, and `wrapper remote list`
accept `--json`. Each prints an array, which is empty when there's nothing to
list. For example, print the ID of every shared session:

```bash
wrapper status --json | jq -r '.[] | select(.shared) | .id'
```

From v0.5.0 on, a session has a `waiting` field:

```bash
wrapper status --json | jq -r '.[] | select(.waiting) | .command'
```

From v0.7.0 on, `wrapper waiting --json` prints an object. `waiting` has the
sessions, and `unreachable` the names of the computers that didn't answer:

```json
{
  "waiting": [
    {
      "computer": "cans-macbook",
      "local": true,
      "session": { "id": "4J8K2PQ7XYZA", "title": "claude", "cwd": "/Users/can/dev/fono" },
      "since": "2026-12-17T19:41:02.5Z",
      "kind": "permission",
      "agent": "Claude Code",
      "question": {
        "text": "Bash command\nRun the tests\nnpm test\nDo you want to proceed?",
        "command": "npm test",
        "complete": true,
        "choices": ["Yes", "No"]
      }
    }
  ],
  "unreachable": []
}
```

`kind` is `permission`, `question`, or `message` when the agent has finished.
Every field from `since` on is absent when Wrapper doesn't know it. `complete` is
`false` when a part of the question isn't on the screen. `command` and `choices`
are `null` when there are none.

The output never contains tokens or keys. It does contain directory names,
device names, addresses, and what an agent asks, so check it before you post it
anywhere.

## In-session keys

Press `Ctrl+\`, release both keys, then press the second key within 1.5
seconds. Use lowercase letters. If you wait too long, Wrapper passes the
prefix to the running program. [Change the prefix](../configuration/environment.md#keybinding-prefix)
if your program already uses it.

| Second key | Original host terminal | Attached CLI |
| --- | --- | --- |
| `s` | Share or restart a stopped gateway | Host only |
| `u` | Stop sharing this session | Host only |
| `w` | Toggle guest typing for this shared session | Host only |
| `?` | Session and gateway status | Connection and typing status |
| `d` | The host can't detach | Detach, leaving the session running |
| Prefix again | Send the literal control key | Same, if typing is allowed |
| `Esc` | Cancel the shortcut | Cancel the shortcut |

## Help and license

`wrapper help`, `wrapper -h`, and `wrapper --help` list commands. Use
`wrapper -V` or `wrapper --version` for the version and `wrapper license`
for the license bundled with the executable.

## Removed commands

`auth`, `telemetry`, `attach --relay`, and `--code` belong to deprecated
[Wrapper Classic](../guides/classic.md#switch-from-classic). Existing
accounts and codes don't transfer to direct pairing.
