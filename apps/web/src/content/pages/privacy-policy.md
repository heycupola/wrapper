---
title: "Privacy Policy"
description: "What Wrapper stores on your devices, how connections work and what third-party providers may see."
updated: 2027-01-02
---

Cupola Labs, LLC publishes Wrapper. This page covers this site, the local-first
CLI and the iOS viewer that pairs directly with it. It does not
describe [Wrapper Classic](/classic/) or the earlier sign-in beta. Your computer runs the terminal and the
gateway. We do not operate a server that receives your sessions, and we do not
collect app usage analytics or advertising identifiers. We do receive
subscription records, as described under
[Downloads and support](#downloads-and-support), your email address if you
sign up for [news by email](#news-by-email), and, if you turn on
[notifications](#notifications), sealed notifications that we pass on and do
not keep.

## This website

These pages, the documentation and the Bash and PowerShell installers are static
files. The site loads no third-party scripts or fonts. If you choose a language,
it stores that choice in a first-party cookie named `wrapper_lang`. The site
sets no other cookies.
The GitHub star count is included when we build the site. Your browser
does not contact GitHub to display it.
Our hosting providers may keep standard request logs, including IP address,
time, requested page and browser type, to operate and protect the site.

## News by email

If you enter your email address on this site, we send you one email to confirm
it. We keep the address only after you confirm. We use it to write about new
releases and the viewer app, and for nothing else. We do not link it to your
use of Wrapper or to a subscription.

[Resend](https://resend.com/legal/privacy-policy) sends the emails and stores
the list for us. It also keeps a record of the emails it sent, including the
ones that ask you to confirm.

The page that confirms your address and the welcome email have an unsubscribe
link, which deletes the address. To see that page again, sign up with the same
address. Every news email has an unsubscribe link too. If you use that one,
Resend keeps the address marked as unsubscribed, so that we do not write to it
again. To have an address deleted at any time, write to
[support@wrapper.sh](mailto:support@wrapper.sh).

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

The iOS viewer keeps your computer's name, public key, network addresses and
pairing details on your device. It stores its credential in the Keychain.
When you choose to scan a QR code, the app reads it on your device.
The camera image is not sent to us. You can also paste the pairing link.

The viewer keeps up to 20 diagnostic reports supplied by iOS in the app's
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

## Notifications

Notifications are off until you turn them on in the iOS viewer. When a program
on your computer says that it waits for you, your computer then sends a request
to a relay that we run at `wrapper.sh`, and the relay passes it to Apple's
notification service, which delivers it to your phone.

The request contains the notification token that Apple gave the app on your
phone, and a short text that your computer sealed with a key only your phone
has: the computer's name, the session's title and, when an agent asks to run a
short command, that command. We cannot read that text, and neither can Apple.
The relay does not store the token, the sealed text or a record of the request.
Our hosting provider may keep standard request logs with your computer's IP
address and the time, as it does for this website.

Your computer keeps the token and the key in its private files until you revoke
the phone, turn notifications off in the app, or delete those files. To send no
notifications from a computer, set `"push": "off"` in its settings. Apple
handles the notification under
[its own privacy policy](https://www.apple.com/legal/privacy/).

## Optional Cloudflare tunnel

Wrapper asks before enabling a temporary Cloudflare quick tunnel. If the
required `cloudflared` tool is missing, downloading it also requires your
permission. Cloudflare carries encrypted traffic and can see IP addresses,
the tunnel hostname, timing and traffic sizes, but not the terminal content.
[Cloudflare's privacy policy](https://www.cloudflare.com/privacypolicy/) applies.
Use `wrapper remote off` to turn the tunnel off.

## Downloads and support

Viewer downloads, subscriptions, beta feedback and platform diagnostics are
handled by the App Store and TestFlight under
[Apple's privacy policy](https://www.apple.com/legal/privacy/).
The App Store version of the viewer asks the App Store, on your device,
whether your subscription is active. The viewer does not ask for payment
details, and the sales reports Apple gives us do not identify you.

When you buy, renew, cancel or get a refund for a subscription, Apple sends us a
notification through [RevenueCat](https://www.revenuecat.com/privacy/), which
passes it to Autumn, our billing service. It includes the product, price, dates,
country or region, and transaction identifiers. It does not include your name,
email address, payment details or terminal content. We use it to manage
subscriptions and understand sales. The record has a random identifier, and we
do not link it to you.

The installers download releases from GitHub. Homebrew uses a tap on GitHub.
The documentation is served by GitHub Pages.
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
