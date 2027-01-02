# Wrapper Gateway Protocol v1

Status: normative contract for the local-first rewrite. The CLI, the gateway
library, and mobile viewers are built against this document in parallel. If an
implementation needs to deviate, change this file first and say so in the
commit message.

## 1. Model

Wrapper has no accounts. The user's machine is the server, and terminal
content travels only between it and a paired device. One hosted service
exists: a relay that passes sealed notifications to Apple and Google
(section 4.5). It is optional, stores nothing and cannot read them.

| Term         | Meaning                                                                                          |
| ------------ | ------------------------------------------------------------------------------------------------ |
| Session host | A `wrapper shell-host` process. Owns one PTY and a loopback WebSocket server (unchanged).        |
| Gateway      | One process per user per machine. Lets paired devices reach **shared** sessions on that machine. |
| Device       | A paired client: the iOS viewer, or another computer's `wrapper` CLI.                            |
| Pairing      | One-time exchange that gives a device a credential for one gateway. Replaces login.              |

Rules that never bend:

- An unshared session is reachable only on loopback with its registry token.
  The gateway never exposes it.
- The gateway listens only while a session is shared, a pairing window is open,
  or a device is connected.
- Every byte between a device and the gateway is end-to-end encrypted with
  Noise (section 3). The network path (LAN, VPN, or a third-party tunnel) is
  untrusted and sees only ciphertext.
- The gateway stores no terminal content. It keeps a static key pair, a list
  of device token hashes and, for a device that asked for notifications, where
  to send them.

## 2. Transport

The gateway serves plain HTTP and WebSocket. Confidentiality and
authentication come from section 3, not from TLS, so the same protocol runs
over `ws://` on a LAN and over `wss://` through a tunnel.

| Route             | Purpose                                                                   |
| ----------------- | ------------------------------------------------------------------------- |
| `GET /healthz`    | `200 {"ok":true,"service":"wrapper-gateway"}`. No other information.      |
| `GET /v1/channel` | WebSocket upgrade. Everything else happens inside this encrypted channel. |

Any other route returns `404`. The gateway accepts WebSocket **binary**
messages only; a text message is a protocol error (close `4002`).

Default port: `9727` (`9728` when `WRAPPER_ENV=development` or `test`). Override with
`WRAPPER_GATEWAY_PORT` or `gateway.port` in `config.json`. Default bind:
`0.0.0.0`; override with `gateway.bind`.

An **address** is a base URL without a path: `ws://192.168.1.20:9727`,
`ws://100.101.102.103:9727`, or `wss://example.trycloudflare.com`. Clients
append `/v1/channel`. An address has scheme `ws` or `wss`, a host, an optional
port, and nothing else (no userinfo, path, query, or fragment), and is at most
255 characters. Its canonical form has a lowercase scheme and host, no default
port, and no trailing slash; receivers normalize before comparing or storing.

## 3. Encryption

### 3.1 Handshake

`Noise_NK_25519_ChaChaPoly_SHA256`, exactly as defined by the Noise Protocol
Framework, revision 34. No PSK.

- Initiator: the device. Responder: the gateway.
- Responder static key: the gateway's X25519 public key, known to the device
  from the pairing URI (section 6). This is what authenticates the gateway.
- Prologue: the 17 ASCII bytes `wrapper-gateway/1`.
- Handshake payloads are empty in v1. A peer MUST fail the handshake if a
  decrypted handshake payload is not empty.

Each handshake message is one WebSocket binary message, with no framing byte:

| #   | Direction        | Tokens  | Bytes                                     |
| --- | ---------------- | ------- | ----------------------------------------- |
| 1   | device → gateway | `e, es` | 32 (ephemeral public key) + 16 (tag) = 48 |
| 2   | gateway → device | `e, ee` | 32 (ephemeral public key) + 16 (tag) = 48 |

After message 2 both sides call `Split()`. The first CipherState encrypts
device → gateway, the second gateway → device. Nonces follow the Noise rule for
ChaChaPoly: 4 zero bytes followed by the 64-bit little-endian counter.
Transport-phase associated data is empty. There is no rekey in v1.

The gateway closes the socket (`4002`) if message 1 is not exactly 48 bytes,
fails to decrypt, or does not arrive within 10 seconds. Likewise the device
fails the handshake if message 2 is not exactly 48 bytes or does not decrypt.

### 3.2 Framing

After the handshake every WebSocket binary message is one **fragment**:

```
fragment = flags (1 byte) || noise_ciphertext
flags    = 0x01 if this is the last fragment of a logical message, else 0x00
```

- All other flag bits are reserved and MUST be zero.
- Plaintext per fragment: at most 32768 bytes (ciphertext at most 32784).
- A **logical message** is the concatenation of fragment plaintexts up to and
  including the fragment with `0x01`. It is one UTF-8 JSON object.
- A logical message is at most 131072 bytes (`MAX_MESSAGE`). A sender
  never exceeds it; a receiver that would exceed it closes with `4002`.
- Fragments of different logical messages never interleave.
- Any decryption failure, reserved flag bit, or invalid JSON closes with `4002`.
  Invalid JSON includes invalid UTF-8 (including a leading byte order mark) and
  any JSON value that is not an object. Reassemble the bytes of all fragments
  before decoding UTF-8: a multi-byte character may span two fragments.

### 3.3 Message kinds

A logical message is one of two things, told apart by which key is present:

- A **control message** has a string `t` (section 4).
- A **session frame** has a string `type` and is one of the frames in
  section 5.1.

A message with both or neither is a protocol error.

A message with a string `t` that is not a valid control message (unknown `t`,
missing or invalid fields) is answered with `error` `bad_request`; during
opening (4.1) that error is followed by close `4003`. A session frame that is
not valid under section 5.1 is dropped.

## 4. Control messages

Field names and string values are exact. Unknown fields are ignored. Any
control message may carry a numeric `id` (an integer from 0 to 2^53 − 1); a
direct reply echoes it.

### 4.1 Opening

The first logical message from the device MUST be `pair` or `auth`, sent
within 10 seconds of the handshake; otherwise the gateway closes with `4008`.

```jsonc
// device → gateway: first contact
{ "t": "pair", "code": "7N4KW02M", "device": { "name": "Can's iPhone", "platform": "ios", "app": "1.0.0" } }

// gateway → device: the only time `token` is ever sent
{ "t": "paired", "deviceId": "dev_3fK9pQ2xLmA1", "token": "<43 chars>", "role": "owner",
  "gateway": { "id": "gw_...", "name": "cans-macbook", "version": "0.3.0", "protocol": 1 },
  "addresses": ["ws://192.168.1.20:9727", "wss://example.trycloudflare.com"] }
```

```jsonc
// device → gateway: every later connection
{ "t": "auth", "deviceId": "dev_3fK9pQ2xLmA1", "token": "<43 chars>" }

// gateway → device
{ "t": "ready", "role": "owner",
  "gateway": { "id": "gw_...", "name": "cans-macbook", "version": "0.3.0", "protocol": 1 },
  "addresses": ["ws://192.168.1.20:9727", "wss://example.trycloudflare.com"] }
```

- `device.platform` is `"ios"`, `"cli"`, or another short lowercase string
  (`[a-z][a-z0-9-]{0,15}`). `device.name` is 1 to 64 characters. `device.app`
  (the client version, at most 32 characters) is optional.
- Every name (`device.name`, `gateway.name`, the pairing URI `n`) counts
  Unicode code points, is not blank, and contains no control characters
  (U+0000–U+001F, U+007F–U+009F) and no bidi overrides or isolates
  (U+202A–U+202E, U+2066–U+2069). Names are printed in terminals, so these are
  refused, not stripped.
- `gateway.id` is `gw_` followed by 12 base64url characters. `token` is the
  canonical 43-character base64url form of 32 bytes.
- `role` is `"owner"` or `"viewer"` (section 7).
- After `paired` the channel is authenticated as the new device; no `auth` is
  needed on that connection.
- `addresses` is the gateway's current list in preference order, at most 6
  entries (here and in `addresses`). The device replaces its stored list with
  it.

On failure the gateway sends `error` (4.4) and closes with `4003`.

### 4.2 Sessions

```jsonc
{ "t": "sessions.list", "id": 1 }
{ "t": "sessions", "id": 1, "sessions": [
  { "id": "4J8K2PQ7XYZA", "title": "zsh", "shell": "/bin/zsh", "cwd": "/Users/can/dev/wrapper",
    "createdAt": "2026-12-17T19:23:11.000Z", "access": "rw" } ] }

{ "t": "sessions.watch" }     // gateway sends `sessions` now and again on every change
{ "t": "sessions.unwatch" }
```

Only shared sessions are listed. `access` is `"rw"` or `"view"` for this
device. `title` is the registry label when present, otherwise the basename of
the shell or wrapped command.

An entry carries `"waiting": true` while its program waits for a person. `wait`
beside it says more:

```jsonc
"waiting": true,
"wait": {
  "since": "2026-12-17T19:41:02.5Z", "kind": "permission", "agent": "Claude Code",
  "question": {
    "id": "Q7M2K9XW4TBA",
    "text": "Bash command\nRun the tests\nnpm test\nDo you want to proceed?",
    "command": "npm test", "complete": true,
    "choices": [{ "label": "Yes", "role": "allow" }, { "label": "No", "role": "deny" }] } }
```

| Field      | Value                                                                                       |
| ---------- | ------------------------------------------------------------------------------------------- |
| `since`    | When the wait began. A key that leaves the question as it is does not change it.            |
| `kind`     | `"permission"`, `"question"`, or `"message"`: the agent has finished. Absent when unknown.  |
| `agent`    | The name of the agent, when the session host knows it.                                      |
| `question` | What is asked, when the host can read all of these fields from the screen.                  |
| `id`       | A new one each time a question appears. Any key that anyone types ends it.                  |
| `text`     | Everything that is asked, as shown. At most 8192 UTF-16 units.                              |
| `command`  | The command that it asks for, row by row as shown. At most 8192 UTF-16 units.               |
| `complete` | `false` when a part is not on the screen or was shortened, by the agent or by the gateway.  |
| `choices`  | At most 20, in their order. A `label` has at most 512 UTF-16 units.                         |
| `role`     | `"allow"` (this once), `"allow-always"` (also later requests), `"deny"`, or `"other"`.      |

- A `\n` in `command` is the end of a row. It can be a line break of the command,
  the space at which a row was wrapped, or nothing at all in the middle of a word.
- A choice with `"terminal": true` has no key that always picks it, or wants text
  next. It can only be made in the terminal, so a device offers no button for it.
- A viewer gets `question` without `id` and `choices`, also while guest typing is on.
- Devices ignore a `kind` or `role` that they do not know: it is then only a wait,
  and `"other"`. All of `wait` is absent from computers before version 0.7.

**Where it comes from.** The session host knows the coding agents in
`packages/terminal/src/agents.json`, in the version that is named there. It finds
them by the process in the foreground, so text that another program prints is no
question, and reads the screen it already keeps in memory. A question counts only
when it is the last thing on the screen and all of its parts are where they
belong. Otherwise the session is a plain terminal. The host does not look while
the terminal asks for a password. A program can also say by itself that it waits
(`wrapper notify --state waiting`); then `kind` is absent.

The registry on disk (section 8) holds `since`, `kind`, `agent` and the id, never
what is asked. The gateway gets that from the host's loopback server, with
`?token=<localToken>&question=1`: one text message, `{}` when nothing is asked,
and the connection closes. Until it has the answer, for at most one second, the
session does not wait for anyone yet.

### 4.3 Opening a session

```jsonc
{ "t": "session.open", "id": 2, "sessionId": "4J8K2PQ7XYZA" }
{ "t": "session.ready", "id": 2, "sessionId": "4J8K2PQ7XYZA", "access": "rw" }
```

A device that can show a synchronized screen (section 5.2) asks for it with the
optional `screen`. Its `seq` is the last screen the device holds of this
session, or 0. Its optional `size` counts as the device's first `resize`, so that
the first screen already fits. The gateway confirms with `"screen": true` when the session host
supports it. Without that field in the reply, the session is a raw stream
(section 5), whatever the device asked for.

```jsonc
{ "t": "session.open", "id": 2, "sessionId": "4J8K2PQ7XYZA", "screen": { "seq": 0, "size": { "cols": 52, "rows": 34 } } }
{ "t": "session.ready", "id": 2, "sessionId": "4J8K2PQ7XYZA", "access": "rw", "screen": true }
```

Peers ignore fields they do not know, so an older gateway answers as before, and
an older device never asks.

After `session.ready` the channel carries session frames for that session
(section 5). A channel carries at most one session for its lifetime. To leave,
the device closes the WebSocket. A device that wants the live list and a
terminal at once opens two channels.

If the session is unknown or not shared the gateway replies `error` with
`not_found` and keeps the channel open.

### 4.4 Other

```jsonc
{ "t": "ping" }                                   // either direction, at most every 25 s when idle
{ "t": "pong" }
{ "t": "addresses", "addresses": ["..."] }        // gateway → device when its address list changes
{ "t": "error", "id": 2, "code": "not_found", "message": "Session is not shared." }
```

| `code`           | When                                                |
| ---------------- | --------------------------------------------------- |
| `bad_request`    | Malformed or unexpected control message             |
| `invalid_code`   | Pairing code wrong, used, or no pairing window open |
| `expired_code`   | Pairing window closed                               |
| `unknown_device` | `deviceId` not found or token mismatch              |
| `revoked`        | Device was revoked                                  |
| `rate_limited`   | Too many attempts                                   |
| `not_found`      | Session unknown or not shared                       |
| `forbidden`      | Action not allowed for this role or this computer   |
| `stale`          | The question is gone or has changed (4.6)           |

`unknown_device` covers both an unknown id and a wrong token so the two cannot
be told apart.

Liveness: the gateway also sends WebSocket ping frames on idle channels and
closes a channel from which it has received nothing, not even a WebSocket
pong, for 60 seconds. Standard WebSocket clients answer pings automatically,
so a device does not have to send `ping` just to stay connected.

### 4.5 Notifications

A device that is not connected cannot see `waiting` (4.2). It can ask the
gateway to send it a notification instead. This is the only part of Wrapper
that uses a server which the user does not run.

```jsonc
// device → gateway: on, or with a new token or key
{ "t": "push.set", "id": 3, "push": { "service": "apns", "token": "<from the service>", "key": "<43 chars>", "sandbox": true } }
// device → gateway: off
{ "t": "push.set", "id": 4 }
// gateway → device
{ "t": "push.ok", "id": 3 }
```

| Field     | Value                                                                                         |
| --------- | --------------------------------------------------------------------------------------------- |
| `service` | `"apns"` (Apple) or `"fcm"` (Google).                                                         |
| `token`   | What that service gave the app: 1 to 1024 characters from `A-Z a-z 0-9 - _ : .`               |
| `key`     | 32 random bytes that the device makes for this gateway, in the form of a device token (4.1).  |
| `sandbox` | Optional. `true` for an app build that uses Apple's development service.                      |

- The device sends `push.set` after the person allowed notifications, and again
  whenever the service gives it a new token. It keeps `key` with the gateway's
  other credentials and makes a new one only when it pairs again.
- The gateway keeps one `push` per device and replaces it. Revoking the device
  removes it. An owner and a viewer may both ask.
- When notifications are turned off on the computer, `push.set` with `push` is
  answered with `error` `forbidden`. Without `push` it always succeeds.

**When.** A shared session waits, and still does after 5 seconds for a
`permission` or `question`, after 60 seconds for a `message`, and at once when
`kind` is unknown: someone at the computer needs no notification for what they
just answered. Every device with a `push` and no open channel then gets one
notification for that `since`. A device gets at most 6 a minute; the rest are
dropped.

**What.** The gateway seals this JSON for each device:

```jsonc
{ "v": 1, "state": "waiting",
  "gateway": { "id": "gw_...", "name": "cans-macbook" },
  "session": { "id": "4J8K2PQ7XYZA", "title": "claude" } }
```

`title` is as in 4.2, cut to 128 UTF-16 units, and empty when the text would not
fit.

When the program asks to run a command, the notification may also carry the
question, so that the person can answer it without opening the app (4.6):

```jsonc
  "question": { "id": "q7Xk2mR9tB4w", "command": "relic run -- bun test", "allow": 0, "deny": 2 }
```

`allow` and `deny` are the `choice` to send for each. `allow` allows this one
command, never more. The gateway adds `question` only when all of this is true:

- the device is an owner;
- the whole command is known, and the question has a choice that allows it once
  and one that refuses it, neither of them only for the terminal;
- no rule of section 4.7 finds a risk in the command;
- the command fits as it is, in at most 256 UTF-16 units and 4 lines. It is
  never shortened.

Otherwise the notification only says that the session waits. A device shows the
two buttons only when its own copy of the rules finds no risk either. It shows
the whole command, and asks the person to unlock the device first.

Sealing is ChaCha20-Poly1305 (RFC 8439) with the device's `key`, a random
12-byte nonce and the 14 ASCII bytes `wrapper-push/1` as associated data. The
sealed value is `nonce || ciphertext || tag`, at most 1024 bytes.

**How.** The gateway sends one HTTPS request per device to the relay:

```jsonc
// POST https://wrapper.sh/api/push
{ "v": 1, "service": "apns", "token": "<from the service>", "sandbox": true, "data": "<sealed, base64url, no padding>" }
```

| Reply | Meaning                                                             |
| ----- | ------------------------------------------------------------------- |
| `204` | Handed to the service.                                              |
| `400` | Not a valid request.                                                |
| `410` | The service no longer knows the token. The gateway forgets `push`.  |
| `429` | Too many. The gateway drops this one.                               |
| `502` | The service did not take it.                                        |
| `503` | The relay is not set up for this service.                           |

The gateway does not retry. The relay sees a service token and bytes it cannot
read; it keeps neither. It hands the service a notification with a general
text, "An agent is waiting for you.", and `data`. The app opens `data` with
`key` and shows the computer and the session instead. If it cannot, the general
text stays.

On Apple's service the notification carries `"mutable-content": 1` and `data`
as the custom key `w`. On Google's it is a data message with the key `w`.

The relay's address is `push` in `config.json`, or `WRAPPER_PUSH`: `"off"`
turns notifications off on this computer, and an `https://` address chooses
another relay. A development gateway (section 2) sends none unless it is given
one.

### 4.6 Answering

An owner can answer the question a session waits with from the list or from a
notification, without opening the terminal. The device names the question and
the choice. It never says what to type: only the computer knows the keys.

```jsonc
{ "t": "session.answer", "id": 7, "sessionId": "4J8K2PQ7XYZA", "question": "q7Xk2mR9tB4w", "choice": 0 }
{ "t": "session.answered", "id": 7, "sessionId": "4J8K2PQ7XYZA" }
{ "t": "error", "id": 7, "code": "stale", "message": "The question is gone." }
```

- `question` is the id from 4.2 or 4.5, 1 to 64 characters. The session host
  makes a new one each time a question appears, and drops it when anyone types.
- `choice` is the index of a choice of that question, from 0 to 19. A choice with `"terminal": true`
  (4.2) gets `stale`.
- The channel must not be attached to a session. It may be the one that watches
  the list. A second answer before the reply to the first gets `bad_request`.
- A viewer gets `forbidden`, also while guest typing is on. A session that is
  unknown or not shared gets `not_found`.

**The check.** The session host owns the terminal, and it checks and types in one
step. It first takes in everything the program has written so far and reads the
question from the screen again. It answers `stale` unless:

1. the id is that of the current question;
2. the question on the screen is the same, letter for letter: its text, its
   command and its choices;
3. the whole question is on the screen;
4. nobody typed in the last half second, and everything typed before has reached
   the program.

Then it types the keys of the choice and drops the id. So a question takes one
answer, whoever gives it first, and the same question asked again is a new one.

The host cannot see a question that the program replaces in that same instant,
before the new one has reached the terminal. Someone at the keyboard has the
same limit.

After `stale` the device says that the question is gone. When the gateway cannot
tell whether the keys were typed, because the session host went away, it closes
the channel with `4008`. When no reply arrives, the device says that it does not
know whether the answer arrived. It never sends an answer again by itself.

### 4.7 Risk rules

These rules sort a command by its words. They are the same in every
implementation: `fixtures/risk-v1.json` holds the word lists, and commands with
their result. No model and no server is asked.

A command comes from a screen, so each `\n` in it (4.2) is read as a line break,
as a space and as nothing. Up to 4 of them are read in every combination. With
more, all are read alike, and up to 100 also with one broken word at a time. A
risk in any reading counts.

| Risk         | The command                                                                  |
| ------------ | ---------------------------------------------------------------------------- |
| `delete`     | deletes files, data or work that was not committed                           |
| `force-push` | replaces history that others may already have                                |
| `production` | changes what runs in production, or publishes something                      |
| `send`       | sends data to another computer                                               |
| `unclear`    | hides what it does, such as a script from the network or hidden characters   |

A command with any of them cannot be answered from a notification. The app shows
the whole command with one sentence for each risk. The rules cannot know
everything: a script can do what its name does not say. So the whole command is
always shown, and a command without a risk is never called safe.

## 5. Session frames

The gateway proxies the session host's loopback server
(`ws://127.0.0.1:<port>?token=<localToken>` from the session registry).

Gateway → device, in order after `session.ready`:

1. `viewer.caps` with `peerId` = the device id, `canInput` = (`access` is
   `rw`), `isOwner` = (`role` is `owner`).
2. Everything the session host sends: `session.opened`, replayed `output`,
   live `output`, `error`, and finally `session.closed`.

With a synchronized screen, `screen` and `screen.lines` take the place of every
`output` (section 5.2).

Device → gateway: `input`, `resize`, `detach`, `screen.ack`, `screen.history`.
The gateway:

- drops `input` when the device's access is `view`;
- forwards the others unchanged;
- ignores every other frame type from a device.

When access changes while attached (the host toggled guest typing) the gateway
sends a new `viewer.caps`.

A device that does not keep up with a raw stream (the gateway's send buffer for
its channel passes a fixed bound) is closed with `4008`; reconnecting gives it a
fresh replay. A synchronized screen never fills that buffer: the session host
stops at a few unconfirmed screens. A host `output` frame too large for one logical message is split into
several `output` frames, never cut inside a character.

### 5.1 Frames

This is the session host's loopback protocol, carried unchanged inside the
channel. A frame is a JSON object with a string `type`; unknown fields are
ignored. `protocolVersion` is optional and must be `1` when present: senders
include it, and frames without it (v0) stay valid.

String limits count UTF-16 code units (names in section 4.1 are the only
fields measured in code points). `sessionId` is 1 to 64 units; `from`, `to`,
and `peerId` are 1 to 128. Integers are within ±(2^53 − 1). A `size` is
`{ "cols", "rows" }`, both positive integers.

| `type`           | Direction      | Fields (`?` = optional)                                                                         |
| ---------------- | -------------- | ----------------------------------------------------------------------------------------------- |
| `input`          | device → host  | `sessionId`, `data` (at most 65536), `from?`, `n?` (positive integer, section 5.3)              |
| `resize`         | device → host  | `sessionId`, `size`, `from?`                                                                    |
| `detach`         | device → host  | `sessionId`, `from?`                                                                            |
| `viewer.caps`    | → device       | `sessionId`, `peerId`, `canInput` (boolean), `isOwner?` (boolean)                               |
| `session.opened` | host → device  | `sessionId`, `size`                                                                             |
| `output`         | host → device  | `sessionId`, `data` (at most 65536), `to?`                                                      |
| `error`          | host → device  | `sessionId?`, `code` (`bad_message`, `wrong_session`, `internal`), `message` (at most 1024)     |
| `session.closed` | host → device  | `sessionId`, `exitCode` (integer or `null`; required)                                           |
| `screen`         | host → device  | See section 5.2                                                                                 |
| `screen.ack`     | device → host  | `sessionId`, `seq` (integer from 0)                                                             |
| `screen.history` | device → host  | `sessionId`, `before` (integer from 0), `count` (1 to 1000)                                     |
| `screen.lines`   | host → device  | `sessionId`, `from` (integer from 0), `count` (integer from 0), `data` (at most 65536), `last` (boolean) |
| `attach`         | legacy         | `sessionId`                                                                                     |
| `signal`         | legacy         | `sessionId`, `to`, `from`, `kind` (`offer`, `answer`, `ice`, `bye`), `data` (at most 65536)     |

`from` and `to` were stamped by the retired relay; devices do not set them.
`attach` and `signal` come from the relay and WebRTC era. They remain valid
frames so older peers still parse, but the gateway never sends them and
ignores them from devices. `fixtures/wire-v1.json` holds valid and invalid
examples.

### 5.2 Synchronized screen

A raw stream sends everything a program draws, in order. On a slow network old
frames wait in front of the current one. With a synchronized screen the session
host runs the program's output through its own terminal, and sends a device what
changed between the last screen it sent and the current one. Screens in between
are skipped. The owner's terminal is not part of this: it still gets the
program's bytes unchanged.

```jsonc
// host → device
{ "type": "screen", "sessionId": "4J8K2PQ7XYZA", "seq": 41, "base": 40,
  "size": { "cols": 120, "rows": 40 }, "top": 310, "scrolled": 2, "first": 0,
  "echo": true, "input": 7, "data": "\u001b[1;40r…", "last": true }
// device → host
{ "type": "screen.ack", "sessionId": "4J8K2PQ7XYZA", "seq": 41 }
```

| Field      | Meaning                                                                                                        |
| ---------- | -------------------------------------------------------------------------------------------------------------- |
| `seq`      | Number of this screen, a positive integer. Later screens have higher numbers. Unique within a session.         |
| `base`     | The screen `data` starts from, or 0 for a complete screen.                                                     |
| `size`     | Columns and rows of the screen.                                                                                |
| `top`      | Lines that have scrolled off the top of the normal screen since the session began.                             |
| `scrolled` | How many of them `data` scrolls into the device's own scrollback.                                              |
| `first`    | The oldest line `screen.history` can still return. `first` = `top` means there is none.                        |
| `echo`     | `false` while the terminal reads a line without showing it, as at a password prompt.                           |
| `input`    | Highest `n` whose `input` the program has had time to answer, or 0 (section 5.3).                              |
| `data`     | Terminal output, at most 65536 UTF-16 units: text, colors, cursor and modes that turn screen `base` into `seq`. |
| `last`     | `false` when more `data` for the same `seq` follows. The other fields repeat.                                  |

Rules for the device:

- `data` is plain terminal output. Feed it to the terminal that shows the
  session. A complete screen (`base` 0) first resets that terminal's modes,
  colors and visible rows, but leaves its scrollback alone.
- Join the `data` of all parts and apply it when `last` is `true`, so that a
  dropped connection never leaves half a screen behind.
- Apply a screen only when `base` is 0 or the `seq` of the screen shown. Otherwise
  drop it and send `screen.ack` with `seq` 0, which asks for a complete screen.
- Confirm every applied screen with `screen.ack`. The host stops after a few
  unconfirmed screens and goes on with the then current one.
- The terminal must have at least `size` columns and rows. After its size changed
  in a way that moves text, ask for a complete screen.
- After a drop, send the last applied `seq` in `session.open`. The host keeps
  recent screens and answers with the difference, or with a complete screen when
  it no longer has that one.

The host sends at most one screen per half round trip, and never more often than
every 20 ms. It measures the round trip with `screen.ack`. A bell, a window title and an
OSC 52 clipboard write since `base` travel in `data`. Not carried: inline images
(Sixel, Kitty, iTerm2), desktop notifications (OSC 9, 777), and whether a full
row continues on the next one.

**Scrollback.** Lines that scroll by slowly arrive with the screens
(`scrolled`). When many scroll by at once they are skipped: then `top` −
`scrolled` is higher than the last `top` the device saw, or `base` is 0. The device gets
them when it wants them:

```jsonc
{ "type": "screen.history", "sessionId": "4J8K2PQ7XYZA", "before": 310, "count": 200 }
{ "type": "screen.lines", "sessionId": "4J8K2PQ7XYZA", "from": 110, "count": 200, "data": "…", "last": true }
```

The reply holds the lines `from` to `from` + `count` − 1, just before `before`,
separated by CR LF, each with its own colors. It covers fewer lines when the host
no longer has them, and none at all (`count` 0) when it has nothing that old. A
long reply comes in several frames, in order, each with whole lines; `last` is
`true` on the final one. The host keeps at least the last 5000 lines of a session, unless the
program cleared them.

### 5.3 Typing ahead

A device may show a typed character before the program's answer arrives. This is
a guess, so it is drawn dimmed, over the screen and never into it, until the host
confirms it. Each `input` carries `n`, counting from 1 on each channel. `input`
in a `screen` is the highest `n` that reached the program at least 50 ms before
that screen was taken; the host sends a screen for it even if nothing changed.

All devices follow the same rules (`fixtures/typing-v1.json`):

1. Guess only for one character sent by itself, from U+0020 to U+007E or from
   U+00A1 to U+024F without U+00AD, and only while the device may type, `echo` is
   `true`, the cursor is visible, no `input` is held (rule 2) and the character
   does not land in the last column. The guess stands at the cursor, or right
   after the guess before it.
2. Any other `input` is held: no new guesses until `input` in a screen reaches its
   `n`. Unless it is Backspace (`0x7F`) or a character that rule 1 lists, trust is
   lost as well.
3. When a screen arrives, judge the guesses in order. A guess is right if the
   screen shows its character in its place and the visible cursor stands behind it
   on the same row; it is removed and earns trust. If it is not right and its `n`
   is at most `input`, it is wrong: all guesses are removed and trust is lost.
   Otherwise stop there.
4. If guesses remain and the cursor is visible, the first one must stand at the
   cursor. Otherwise all are removed and trust is lost.
5. `echo` `false`, a complete screen, a lost connection and losing the right to
   type remove all guesses and trust.
6. Show guesses only while there is trust, and only when the last right guess took
   at least 100 ms from the key to the screen. On a fast network there is nothing
   to hide.

So the first character after Return is never shown early, and nothing typed at a
password prompt is shown at all.

### Close codes

| Code   | Meaning                            |
| ------ | ---------------------------------- |
| `1001` | Gateway is shutting down           |
| `4001` | Session ended                      |
| `4002` | Protocol error                     |
| `4003` | Unauthorized                       |
| `4008` | Timed out or rate limited          |
| `4011` | Session was unshared               |
| `4012` | Device was revoked while connected |

## 6. Pairing

`wrapper pair` opens a **pairing window** on the gateway and shows a pairing
URI as a QR code and as text.

```
wrapper://pair?v=1&k=<key>&c=<code>&n=<name>&a=<address>&a=<address>
```

| Param | Value                                                                         |
| ----- | ----------------------------------------------------------------------------- |
| `v`   | `1`                                                                           |
| `k`   | Gateway static public key: 32 bytes, base64url, no padding (43 characters)    |
| `c`   | Pairing code: 8 characters, no dash                                           |
| `n`   | Gateway display name, percent-encoded                                         |
| `a`   | One address (section 2), percent-encoded. Repeated, preference order, 1 to 6. |

Parsing rules, so every implementation accepts the same URIs:

- Values are percent-decoded; `+` is a literal plus, not a space. Encoders
  write spaces as `%20`.
- `v`, `k`, `c`, and `n` appear exactly once. Unknown parameters are ignored.
- `k` must be canonical (the unused low bits of its last character are zero).
- `c` is 8 uppercase alphabet characters.
- Addresses are normalized (section 2); duplicates are dropped.
- A URI is at most 2048 characters.

Pairing code: 8 characters from `0123456789ABCDEFGHJKMNPQRSTVWXYZ`, shown as
`XXXX-XXXX`. Matching ignores case, dashes, and spaces.

A pairing window:

- lasts 5 minutes and is consumed by the first successful `pair`;
- is invalidated after 5 wrong codes;
- carries the role the new device will get (`owner` by default,
  `viewer` with `wrapper pair --view-only`).

The gateway accepts at most 10 `pair` attempts per minute in total.

The device stores, per gateway: id, name, static public key, address list,
device id, and token. On iOS the token lives in the Keychain. Scanning a
pairing URI for a gateway that is already paired (same `k`) updates its address
list and pairs again only if the stored credential is rejected.

## 7. Devices and access

| Role     | Sessions listed | Typing                                                    |
| -------- | --------------- | --------------------------------------------------------- |
| `owner`  | All shared      | Always (`rw`)                                             |
| `viewer` | All shared      | Only while the session has guest typing on (`Ctrl+\` `w`) |

- Device id: `dev_` followed by 12 base64url characters.
- Device token: 32 random bytes, base64url, no padding. The gateway stores only
  its SHA-256 (lowercase hex of the hash of the token's 43 ASCII characters)
  and compares in constant time.
- `<config>/gateway/devices.json`, mode `0600`:
  `{ "version": 1, "devices": [{ "id", "name", "platform", "role", "tokenHash", "createdAt", "lastSeenAt", "push"? }] }`.
  `push` is the object of section 4.5.
- `<config>/gateway/identity.json`, mode `0600`:
  `{ "version": 1, "gatewayId", "name", "privateKey", "publicKey", "createdAt" }`
  with keys as base64url. Created on first start and never rotated implicitly.
- Revoking a device removes its record and closes its channels with `4012`.
  A later `auth` with the revoked credential gets `revoked` at least until the
  gateway restarts, and `unknown_device` after that.

Rate limits: 10 failed `auth` attempts per minute in total, then
`rate_limited` and close `4008`. While limited, an `auth` with a valid
credential is still accepted, so nobody who can reach a public address can
lock paired devices out. At most 32 channels that have not finished opening
(4.1) at once.

## 8. Shared sessions

The gateway reads the session registry (`<state>/sessions-direct.json`). It exposes a
record only while `shared` is `true`. The registry record gains:

| Field        | Type    | Meaning                                            |
| ------------ | ------- | -------------------------------------------------- |
| `guestInput` | boolean | Viewers may type in this session. Default `false`. |
| `waiting`    | boolean | The program waits for a person. Typing clears it. Default `false`. |
| `wait`       | object  | `since`, `kind`, `agent` (4.2), and `question`: its id, no more. |

When a record stops being shared or disappears, the gateway closes every
channel attached to it (`4011` unshared, `4001` ended) and pushes a fresh
`sessions` to watchers.

## 9. Reaching the gateway

The address list is built in this order:

1. Private LAN IPv4 addresses of active interfaces, as `ws://<ip>:<port>`.
2. A Tailscale address when one exists (an interface address in
   `100.64.0.0/10`), as `ws://<ip>:<port>`.
3. Hosts from `gateway.hosts` in `config.json`, as given.
4. The tunnel URL, when remote access is on.

Remote access is the `remote` key in `config.json`:

| Value      | Behavior                                                            |
| ---------- | ------------------------------------------------------------------- |
| `"ask"`    | Default. The first `wrapper share` asks once and stores the answer. |
| `"tunnel"` | The gateway keeps a tunnel open while it runs.                      |
| `"off"`    | LAN, VPN, and configured hosts only.                                |

The v1 tunnel provider is a Cloudflare quick tunnel
(`cloudflared tunnel --url http://127.0.0.1:<port>`): no account, a random
`https://*.trycloudflare.com` URL that lasts as long as the process. The
provider sits behind an interface so others can be added. Because of section 3
the tunnel operator sees only ciphertext.

The tunnel URL changes when the gateway restarts. A device learns the new one
from `ready`/`addresses` whenever it connects by any path, or from a fresh
pairing URI.

Device connection strategy: try every stored address; start private addresses
(`ws://` to RFC 1918, `100.64.0.0/10`, `.local`) immediately and the rest
after 400 ms; the first channel to complete `auth` wins and the others are
closed. Classification looks at the host only; loopback (`127.0.0.0/8`,
`localhost`) also counts as private. When pairing, the race ends at the
handshake: the device sends `pair` on the first channel whose handshake
completes and closes the others, because a pairing code is single use and
every extra attempt counts against the window's wrong-code limit.

## 10. CLI surface

| Command                                 | Behavior                                                                                  |
| --------------------------------------- | ----------------------------------------------------------------------------------------- |
| `wrapper share [command...]`            | Wrap and share. Starts the gateway if needed. Shows the pairing QR when no device exists. |
| `wrapper pair [--view-only]`            | Open a pairing window, show QR and code, wait for the device.                             |
| `wrapper devices`                       | List paired devices.                                                                      |
| `wrapper devices revoke <id>`           | Revoke one.                                                                               |
| `wrapper gateway status`                | Running or not, port, addresses, connected devices.                                       |
| `wrapper gateway stop`                  | Stop it. Shared sessions stay shared and the next share restarts it.                      |
| `wrapper gateway run`                   | Internal: run in the foreground.                                                          |
| `wrapper remote add <pairing-uri>`      | Pair with another computer. Use `-` to read a link from stdin and `--name` for an alias. |
| `wrapper remote list`                   | List paired computers. Never prints tokens.                                               |
| `wrapper remote remove <name>`          | Forget a paired computer. Its gateway keeps the device until it is revoked there.         |
| `wrapper attach --remote <name> [--id]` | Attach to a shared session on a paired gateway.                                           |
| `wrapper waiting [--json]`              | What waits, here and on the computers from `wrapper remote`, longest first.                |
| `wrapper notify [--state <state>]`      | Ring the doorbell. With `waiting` or `working`, also set `waiting` in section 4.2.        |
| `wrapper setup claude [--remove]`       | Add or remove the two Claude Code hooks that call `wrapper notify --state`.               |

`Ctrl+\` `s`, `u`, `w`, `?` keep their meaning: share, unshare, toggle guest
typing, status. Removed: `wrapper auth *`, `wrapper telemetry *`,
`wrapper attach --relay`, `--code`.

Gateway process state lives in `<state>/gateway.json`
(`{ "pid", "port", "startedAt", "version", "controlPort", "controlToken" }`,
mode `0600`; the last two are for section 12). It is written once both
listeners are up and removed on exit; `<state>/gateway.lock` keeps a second
gateway from starting. The gateway exits 60 seconds after the last shared
session, pairing window, and connected device are gone.

## 11. Fixtures

`fixtures/gateway-v1.json` holds, for the Rust (`wrapper-protocol`) and Swift
implementations:

- Noise NK handshake and transport vectors (fixed static and ephemeral keys,
  the two handshake messages, and several transport ciphertexts in each
  direction), checked against the published Noise test vectors;
- fragmentation cases, including a logical message that spans three fragments;
- every control message in section 4;
- pairing URIs with their parsed form, plus URIs that must be rejected.

`fixtures/push-v1.json` holds sealed notifications (section 4.5) with their
keys and nonces, and values that must not open.

`fixtures/risk-v1.json` holds the word lists of section 4.7, and commands with
the risks they have.

Two more files cover sections 5.2 and 5.3:

- `fixtures/screen-v1.json`: real program output, the `screen` data for it, and
  the text and cursor both must end with;
- `fixtures/typing-v1.json`: typed input and screens, and the guesses to show.

An implementation is conformant when it reproduces every vector byte for byte.
`cargo test -p wrapper-protocol` replays every section, plus
`fixtures/wire-v1.json` for section 5.1.

All files are checked in and never regenerated implicitly; change this
document before changing them. The `conventions` field explains the encoding;
the structure only grows. Control message JSON is compared structurally, not
byte for byte.

## 12. Local control API (local only)

Not part of the device protocol: devices never see it, and mobile viewers do
not implement it. It is how the CLI on the same machine drives its own gateway
(`wrapper pair`, `devices`, `gateway status|stop`, the remote-access toggle).
The CLI is its only client.

- A separate HTTP listener bound to `127.0.0.1` only, on any free port,
  published as `controlPort` in `<state>/gateway.json`.
- Every request carries `Authorization: Bearer <controlToken>` (32 random
  bytes, base64url, new on every start; compared in constant time). Missing or
  wrong: `401`.
- Requests with an `Origin` header, or whose `Host` is not `127.0.0.1` or
  `localhost` (any port), get `403`, so web pages cannot reach the API, even
  through DNS rebinding.
- Bodies are JSON objects with `Content-Type: application/json`, at most
  4096 bytes. Unknown body fields are a `400`.
- Errors: `{ "error": { "code", "message" } }`, where `code` is one of
  `unauthorized`, `forbidden`, `not_found`, `method_not_allowed`,
  `bad_request`, `payload_too_large`, `too_many_requests`, `no_addresses`,
  `not_configured`, `unavailable`, or `internal`.

| Request                                | Body                               | Reply                                                                                                                                                                                                                                                           |
| -------------------------------------- | ---------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET /v1/status`                       |                                    | pid, version, gateway id, name, public key, port, addresses, tunnel, pairing, connected devices, shared sessions                                                                                                                                                |
| `POST /v1/pairing`                     | `{ "role"?: "owner" \| "viewer" }` | `{ windowId, role, code, formattedCode, uri, expiresAt, addresses }`. Cancels any open window. `409 no_addresses` when the address list is empty.                                                                                                               |
| `GET /v1/pairing/<windowId>[?wait=ms]` |                                    | `{ "status": { "state": "open", "expiresAt" } }`, or `paired` (with `deviceId`), `expired`, `cancelled`, `invalidated`. With `wait`, holds the request until the state leaves `open` or the wait ends (at most 60000 ms; at most 16 waits at once, then `429`). |
| `DELETE /v1/pairing/<windowId>`        |                                    | `{ "ok": true }`; `404` if that window is not open.                                                                                                                                                                                                             |
| `GET /v1/devices`                      |                                    | `{ "devices": [{ id, name, platform, role, createdAt, lastSeenAt, channels, push }] }`. `push` is `true` when the device asked for notifications. Never includes token hashes, notification tokens or keys.                                                                                                                                                  |
| `PATCH /v1/devices/<id>`               | `{ "name" }`                       | `{ "ok": true }`. Name rules as in 4.1.                                                                                                                                                                                                                         |
| `DELETE /v1/devices/<id>`              |                                    | `{ "ok": true }`. Revokes it and closes its channels with `4012`.                                                                                                                                                                                               |
| `GET /v1/tunnel`                       |                                    | `{ "tunnel": { status, url, error, enabled } }`                                                                                                                                                                                                                 |
| `PUT /v1/tunnel`                       | `{ "enabled": boolean }`           | Same as `GET`. `409 unavailable` when no verified `cloudflared` exists (downloading it needs the user's consent, which only the CLI can ask for); `409 not_configured` without a tunnel provider.                                                               |
| `POST /v1/stop`                        |                                    | `{ "ok": true }`, then the gateway shuts down (channels close with `1001`).                                                                                                                                                                                     |

Times are ISO 8601 strings. `status` is `starting`, `running`, `restarting`,
`error`, or `off`.
