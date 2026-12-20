# AI coding from your phone

Start an AI coding CLI on your computer, then follow it, answer its questions
and approve its next step from your phone. The agent runs on your computer, in
your project, with your tools and credentials. The phone is a screen and
keyboard for that terminal.

Nothing here is specific to AI. Wrapper shares any terminal program: agents,
editors, test runners, `htop`, tmux or a plain shell.

## Before you start

1. [Install the local-first CLI](installation.md) on the computer that has
   your code.
2. Install your AI CLI there and sign in to it, for example Claude Code
   (`claude`) or Codex (`codex`). Wrapper does not install, configure or sign
   in to it.
3. Pair your phone with the [mobile viewer](mobile-viewer.md).

## Share an agent

Share a shell, then start the agent in it:

```bash
cd ~/code/my-project
wrapper share
claude
```

Open the session on your phone. When the agent exits, the shell stays, so you
can start it again from the phone.

To share only the agent, and end the session when it exits:

```bash
wrapper share -- codex
```

If the agent already runs in a Wrapper session, for example after
[`wrapper install`](installation.md#optional-wrap-every-new-terminal), press
`Ctrl+\` then `s` to share it without a restart.

While the phone is attached, the session uses the smallest connected screen.
The agent's output reflows to phone width on the computer too.

## Decide who can approve

The phone acts as your user account. An owner device can type anything you
could type at the computer: answer the agent, approve its commands, or quit it
and run any command in the shell.

| You want                                   | Do this                                              |
| ------------------------------------------ | ---------------------------------------------------- |
| Watch and approve from your own phone      | Pair it with `wrapper pair` (owner)                  |
| Let a device only watch                    | Pair it with `wrapper pair --view-only`              |
| Let view-only devices type in one session  | `Ctrl+\` then `w` in the host terminal; again to stop |

Wrapper adds no sandbox. Use the agent's own permission settings to limit what
it may do without asking. Every paired device sees every shared session, not
only the agent's. When you are done, unshare with `Ctrl+\` then `u`. See
[Who can type](remote-share.md#who-can-type).

## Reach it away from your desk

- **Same Wi-Fi:** works directly.
- **Elsewhere:** run [Tailscale](../reference/transports.md#tailscale-and-other-private-networks)
  on the computer and the phone. `wrapper remote on` allows a
  [Cloudflare quick tunnel](../reference/transports.md#cloudflare-quick-tunnel)
  instead. Its address changes when the gateway restarts, and it can fail.
- **Stay awake:** a sleeping or offline computer cannot be reached. On macOS,
  `caffeinate -i wrapper share` prevents idle sleep while the session runs.
  For long runs, use an [always-on Linux host](linux-remote.md) with tmux.
- **No phone alerts:** the [doorbell](local-attach.md#doorbell) shows a
  desktop notification on the computer. Do not count on it to reach your phone.

## Privacy

Wrapper encrypts the terminal between your computer and your devices, and
sends nothing to AI providers. The AI CLI is a separate program. It sends your
prompts, the files it reads and command output to its provider, under that
provider's terms and your account with it. Wrapper cannot see or limit that
traffic.

- Every device that opens the session sees what the agent prints, including
  secrets it reads from files or the environment.
- Keep pairing codes, links and agent output off screen shares and recordings.
- Wrapper is not affiliated with Anthropic, OpenAI or other AI providers.
  Product names belong to their owners.

More in [Security and privacy](../configuration/security.md).
