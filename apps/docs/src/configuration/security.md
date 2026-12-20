# Security and privacy

Wrapper gives access to a live shell, so it treats terminal content as
sensitive. A session is reachable only from your own user account on your own
computer until you share it.

## No accounts

There is no Wrapper account or hosted backend. The
[mobile viewers](../guides/mobile-viewer.md) are distributed separately.
Pairing replaces login: each device gets its own credential for one computer,
and you can revoke it there. The iOS viewer uses Keychain; the Android
viewer encrypts credentials with an Android Keystore key.

Wrapper collects no telemetry and no analytics. The website and these docs are
static pages without analytics or third-party scripts.

## Trust boundaries

| Who                                    | Can do                                               |
| -------------------------------------- | ---------------------------------------------------- |
| Programs running as your user, and root | Read your session registry and attach to any session |
| Other users on the same computer       | Nothing. Wrapper's files and directories are private |
| A paired owner device                  | Open every shared session and type                   |
| A paired view-only device              | Open every shared session and watch; type only with guest typing on |
| Anyone else on the network             | Reach the gateway port while it runs, but not open a session |
| The network path (Wi-Fi, VPN, tunnel)  | See encrypted traffic and connection metadata        |

Wrapper cannot protect you from malware that runs as your user. It can read the
same files you can.

## Local sessions

- Each session listens on `127.0.0.1` only, with its own random 256-bit token.
- The token is stored only in `sessions-direct.json` (mode `0600`, directory `0700`).
- A connection without the token is refused before it reaches the shell.
- Tokens are removed from logs.

## Shared sessions and the gateway

The gateway is the only part of Wrapper that listens on the network.

- It runs only while a session is shared, a pairing window is open, or a device
  is connected.
- It exposes shared sessions only. A local session is never reachable through
  it.
- Every byte between a device and the gateway is encrypted with the Noise
  protocol (`Noise_NK_25519_ChaChaPoly_SHA256`). The device checks the gateway's
  public key, which it learned from the pairing code, so a network in the
  middle cannot pretend to be your computer.
- The gateway stores no terminal content. It keeps a key pair and a list of
  devices with a SHA-256 hash of each device token.
- It listens on `0.0.0.0` by default. Set `gateway.bind` to limit it to one
  address. See [Configuration](environment.md#settings-file).

A local control interface on `127.0.0.1` lets the `wrapper` command manage the
gateway. It needs a token from `gateway.json` and refuses requests from web
pages.

## Pairing

- A pairing window lasts 5 minutes, works once, and closes after 5 wrong codes.
- The gateway accepts at most 10 pairing attempts per minute.
- After 10 failed device logins in a minute, the gateway refuses further
  attempts until the minute is over. Devices with a valid credential still get
  in, so nobody can lock your devices out.
- `wrapper devices revoke <id>` deletes a device's credential and disconnects it.

The pairing QR code and link contain a one-time code. Anyone who uses it before
you do gets a device. Keep it off screen shares and streams.

## Who can type

You can always type in the host terminal. Owner devices can always type.
View-only devices can type only while guest typing is on for that session
(`Ctrl+\` then `w`, or `wrapper share --writable`). Unsharing turns guest typing
off.

An owner device has the same power as you at your keyboard. Pair as owner only
devices you own, and revoke a device you lose.

## Where data goes

| Path                    | Terminal content         | Metadata visible to others                                         |
| ----------------------- | ------------------------ | ------------------------------------------------------------------ |
| Local attach            | Stays on your computer   | None                                                               |
| Local network           | Encrypted end to end     | Devices on the network see IP addresses, ports, timing, and sizes  |
| Tailscale or VPN        | Encrypted end to end     | The VPN provider sees what its own service records                 |
| Cloudflare quick tunnel | Encrypted end to end     | Cloudflare sees your computer's and the device's IP addresses, the tunnel hostname, timing, and traffic sizes |

The tunnel is off until you allow it. See
[Connection paths](../reference/transports.md#cloudflare-quick-tunnel).

Programs you run in a session, such as AI coding CLIs, send data under their
own terms. See [AI coding privacy](../guides/ai-coding.md#privacy).

## Report a vulnerability

Do not open a public issue. Email [can@wrapper.sh](mailto:can@wrapper.sh) or
open a
[private security advisory](https://github.com/heycupola/wrapper/security/advisories/new)
on GitHub. The full policy is in
[`SECURITY.md`](https://github.com/heycupola/wrapper/blob/main/SECURITY.md).
