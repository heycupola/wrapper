# Security and privacy

A shared terminal can show source code, file paths, and secrets printed by
your tools. Anyone who can type at its shell prompt can run commands as you.
Check the host's paired devices before sharing a sensitive project.

## Cut off access

- **One session:** press `Ctrl+\`, release both keys, then press `u` in
  the original host terminal. Remote viewers disconnect; local work continues.
- **One device:** run `wrapper devices` on the host and
  [revoke its device ID](../guides/devices.md#revoke-a-device). Do this for
  a lost phone or an unfamiliar pairing, even if it says `offline`.
- **All remote connections:** run `wrapper gateway stop`. This buys you
  time to check the device list. It doesn't revoke devices or clear share
  flags. Unshare private sessions and revoke unwanted devices before
  starting the gateway again.

`wrapper remote off` disables the Cloudflare tunnel only. It doesn't stop
devices on your LAN or VPN.

## No accounts

The local-first CLI uses device credentials instead of a Wrapper account.
There is no Wrapper-operated session server, account recovery service, or
telemetry. The host keeps its own device list. If you lose the host's
identity files, you'll need to pair your devices again.

## Notifications

Notifications are the one thing that passes through a server we run. They are
off until you turn them on in the app, and
[`"push": "off"`](environment.md#settings-file) turns them off on a
computer.

| Who | What they get |
| --- | --- |
| The relay at `wrapper.sh` | The phone's notification token, sealed text it can't read, and your computer's IP address. It stores none of them |
| Apple | The same token and sealed text, and the general line "An agent is waiting for you." |
| Your phone | The computer's name, the session's title and, on an owner's phone, the short command an agent asks to run, opened with a key that only it and that computer have |

The command is the only terminal content that a notification can hold. It is
there only when it can be [answered from the notification](#answers-from-a-phone).
The computer keeps
each phone's token and key in its private `devices.json` until you
[revoke the device](../guides/devices.md#revoke-a-device) or turn notifications
off in the app. The relay's code is in
[`apps/web/api/push.ts`](https://github.com/heycupola/wrapper/blob/main/apps/web/api/push.ts),
and the format is in
[the protocol](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md).

## Answers from a phone

An owner's phone can answer an agent's question without opening the terminal.

- **The answer belongs to one question.** It carries the question's number. The
  computer reads the screen again and types only if that same question, with the
  same command and choices, is still there. Otherwise it types nothing and the
  phone says that the question is gone.
- **The phone never says what to type.** It names a choice. The computer knows
  the key for it.
- **A view-only device can't answer**, also while guest typing is on. It gets no
  command in a notification.
- **Some commands need the app.** A command that deletes, force-pushes, touches
  production or sends data away has no buttons on the notification. In the app a
  sentence says what it does. Fixed rules on your devices decide this, not a
  service or a model. They can miss something, so read the command.
- **The phone must be unlocked** to answer from a notification.

One limit remains, as at the keyboard: if the agent replaces its question in the
same instant, before the new one has reached the screen, the key goes to the
new one.

## Trust boundaries

| Who | What they can access |
| --- | --- |
| Your local user and root | The session registry, saved credentials, and local sessions, including unshared ones |
| Paired owner | Every shared session, with typing |
| Paired viewer | Every shared session, with typing only where guest input is enabled |
| Other devices on the network | A reachable gateway's health check, not the terminal |
| Network operators | Connection metadata and encrypted device traffic |
| The notification relay and Apple | A phone's notification token and sealed text, only with [notifications](#notifications) on |

Sharing doesn't create a sandbox. A paired device doesn't get a list of
unshared sessions, but an owner with shell access can run programs with
your local user's permissions. Don't use a shared shell to isolate mutually
untrusted users.

## Pairing

The QR code and link contain a one-time credential and the gateway's public
key. Only use a code you received privately from a host you trust. On a
phone, check the displayed name and code before confirming.

- An invitation works once, for up to five minutes. Five wrong codes close
  the window. The host accepts at most ten pairing attempts per minute.
- The first successful device stays paired until revoked. It can open
  **future** shared sessions too. Closing the viewer doesn't remove it.
- If you exposed a code, cancel the prompt with `Ctrl+C` and check
  `wrapper devices`. Revoke any pairing you don't recognize.

On the host, the gateway stores a hash of each device token. A paired CLI
stores its credential in `remotes.json`. The iOS viewer uses the Keychain.
Don't share or sync Wrapper's [private files](environment.md#directories).

## Who can type

Use `wrapper pair --view-only` for a guest. `Ctrl+\` then `w` on the host
changes typing for **all** view-only devices in that session, not one person.
Owners can always type. `--writable` enables guest typing whenever you start
sharing that session. See [Devices and guests](../guides/devices.md).

## What a new viewer sees

A viewer can scroll back. The host keeps at least the last 5,000 lines of the
session in memory, and up to 256 KiB of raw output for older viewers. This
can include output from **before you shared** or while the session was
unshared. Clearing the screen is not a privacy boundary.
Start a fresh session if a guest shouldn't see earlier output.

Keep credentials out of command arguments, session output, and screenshots.
Session listings can include the command and working directory. Unsharing
can't take back anything a viewer has already seen or recorded.

## Typing at a password prompt

On a slow network a device shows typed characters before the host has
answered. It never does that while the terminal has echo turned off, as at a
password prompt, or on a device that can't type. What you type at such a
prompt appears nowhere, as without Wrapper.

## What an agent asks

From v0.7.0 on, the host reads the screen of [the coding agents it
knows](../guides/ai-coding.md#see-which-agent-waits) to tell you what they wait
for.

- It looks only while such an agent is in the foreground, and never while the
  terminal has echo turned off, as at a password prompt.
- The question stays in the memory of the session. The registry on disk has only
  the time, the kind of wait and the agent's name.
- Paired devices get it for shared sessions over the same encrypted connection as
  the terminal. A view-only device gets the question without its answers.
- An agent's screen can contain text that someone else wrote, such as a file it
  read. Wrapper takes only a complete prompt at the end of the screen for a
  question, but a program can draw anything. Read the command before you answer.

## Local sessions

Each session's attach listener binds to `127.0.0.1`. It requires a random
256-bit token from `sessions-direct.json`. Wrapper writes private files with
mode `0600` in directories with mode `0700`. Processes running as your user
can read the same files. Local attach doesn't use the network gateway.

## Shared sessions and the gateway

Pairing or sharing starts a gateway on your computer. By default it listens
on `0.0.0.0:9727`. On a server, [limit the listening address](../guides/linux-remote.md#limit-where-the-gateway-listens)
or restrict inbound access to a private network.

The device verifies the gateway key learned during pairing. Terminal
messages travel end to end between the device and the host using
`Noise_NK_25519_ChaChaPoly_SHA256`, even through a tunnel. The gateway
checks device credentials and share permissions, and doesn't save terminal
output. A separate, token-protected loopback interface handles local CLI
management. See [Architecture](../reference/architecture.md).

## Where data goes

- **LAN or VPN:** the network can observe endpoints, timing, and traffic
  sizes. Your VPN provider's own policies apply.
- **[Optional Cloudflare tunnel](../reference/transports.md#cloudflare-quick-tunnel):**
  Cloudflare can see IP addresses, the tunnel hostname, timing, and traffic
  sizes, but not the terminal content.
- **Tools you run:** an [AI agent](../guides/ai-coding.md#privacy), Git
  client, or other program can make its own network requests. Wrapper
  doesn't change that program's data policy.
- **Installation and support:** downloads, the App Store, website requests,
  and support messages are separate from terminal traffic. Read the
  [privacy policy](https://wrapper.sh/privacy-policy/) for details.

## Report a vulnerability

Do not open a public issue. Email [can@wrapper.sh](mailto:can@wrapper.sh) or
open a
[private security advisory](https://github.com/heycupola/wrapper/security/advisories/new)
on GitHub. The full policy is in
[`SECURITY.md`](https://github.com/heycupola/wrapper/blob/main/SECURITY.md).
