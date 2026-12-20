---
title: "Privacy Policy"
description: "What Wrapper stores on your devices, how connections work and what third-party providers may see."
updated: 2026-12-18
---

Cupola Labs, LLC publishes Wrapper. This page covers this site, the local-first
CLI and the iOS and Android viewers that pair directly with it. It does not
describe [Wrapper Classic](/classic/) or the earlier sign-in beta. Your computer runs the terminal and the
gateway. We do not operate a server that receives your sessions or collect
analytics or advertising identifiers.

## This website

These pages, the documentation and the Bash and PowerShell installers are static
files. The site sets no cookies and loads no third-party scripts or fonts.
The GitHub star count is included when we build the site. Your browser
does not contact GitHub to display it.
Our hosting provider may keep standard request logs, including IP address,
time, requested page and browser type, to operate and protect the site.

## Your computer

The CLI keeps [configuration and state](https://docs.wrapper.sh/configuration/environment.html)
in private files under your user account. These may include:

- the gateway's identity key pair and computer name;
- paired device names, platforms, roles, credential hashes and pairing and last-use times;
- running sessions, their local access tokens and sharing settings;
- addresses and credentials for other computers this CLI can connect to;
- preferences, such as the optional tunnel setting, and local diagnostic logs.

These files are not sent to us. The session host holds recent output in
memory for reconnecting devices. The gateway does not save terminal content.
Commands you run may independently write files or send data. For example,
an AI coding tool may send prompts, files or terminal output to its own
provider. Wrapper does not change that tool's settings or data policy.

## Your phone or tablet

The viewers keep your computer's name, public key, network addresses and
pairing details on your device. The iOS viewer stores its credential in the
Keychain. The Android viewer encrypts pairing data using a key in Android
Keystore. When you choose to scan a QR code, the app reads it on your device.
The camera image is not sent to us. You can also paste the pairing link.

The iOS viewer keeps up to 20 diagnostic reports supplied by iOS in the app's
local cache. They may include stack traces and process metadata. The viewer
does not send them to us automatically. You can choose to share them from
Settings.

## Sharing a session

Only sessions you share are accessible to paired devices. Treat a pairing
code like a password: whoever uses it first can pair. An owner can type in
all shared sessions. A view-only device can type only when you enable guest
input for that session.

The device connects directly over your local network, through a private
network such as Tailscale, or via a tunnel you enable. Wrapper encrypts
terminal content between the device and the gateway on all these paths.
Network operators may see connection metadata. Your VPN provider's policies
apply if you use one.

## Optional Cloudflare tunnel

Wrapper asks before enabling a temporary Cloudflare quick tunnel. If the
required `cloudflared` tool is missing, downloading it also requires your
permission. Cloudflare carries encrypted traffic and can see IP addresses,
the tunnel hostname, timing and traffic sizes, but not the terminal content.
[Cloudflare's privacy policy](https://www.cloudflare.com/privacypolicy/) applies.
Use `wrapper remote off` to turn the tunnel off.

## Downloads and support

Mobile downloads, purchases, beta feedback and platform diagnostics are
handled by the relevant store or testing service under its own policies
([Apple](https://www.apple.com/legal/privacy/), [Google](https://policies.google.com/privacy)).
The viewers do not ask for payment details.

The installers download releases from GitHub. Homebrew uses a tap on GitHub.
[GitHub's privacy policy](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
applies to those requests and to reports on GitHub. Issues and discussions are
public. If you contact us directly, we receive the information you choose to
send. Do not include secrets or terminal content.

## Removing data

Use `wrapper devices revoke <id>` on the host to revoke a pairing, then
remove that computer from your viewer. Stop your sessions and follow the
[uninstall instructions](https://docs.wrapper.sh/guides/installation.html#uninstall)
to delete the CLI, its configuration and its state. Removing a program by
itself may leave its data behind.

## Changes and contact

If this policy changes, we will update this page and the date above.
Questions: [support@wrapper.sh](mailto:support@wrapper.sh). See
[private security reporting](/support/#security) and our
[Terms of Service](/terms-of-service/).
