# Work with coding agents

Start a task at your desk, review a proposed edit on your phone, then run
the tests from your laptop. All three views use the same checkout, tools,
and running agent. Wrapper shares the terminal, so the agent doesn't need
a plugin.

Claude Code and Codex have remote features of their own.
[Compare them with Wrapper](https://wrapper.sh/compare/) if you're still
choosing.

## Before you start

On the computer with your code, [install Wrapper](installation.md).
Install and sign in to your agent there, just as you would without Wrapper.
Check that the agent runs in your project directory. Wrapper doesn't
provide a model, credentials, or an agent subscription.

Use your own [iPhone or iPad](mobile-viewer.md) or [second computer](remote-share.md)
as an owner if you want to answer prompts. Check `wrapper devices` on the
host before sharing a private project.

## Share an agent

For a session that ends with the agent, run **one** of these in your
project directory.

Claude Code:

```bash
wrapper share -- claude
```

Codex:

```bash
wrapper share -- codex
```

The `--` separates Wrapper's options from the program and its arguments.
On the first share, complete pairing before the agent starts.

**Want the shell after the agent exits?** Start `wrapper share` instead.
At the new shell prompt, run `claude` or `codex`. After the agent exits you
can run `git diff`, start your test suite, or launch the agent again in the
same shared shell.

**Want to start privately?** Use `wrapper run -- claude`. Press `Ctrl+\`
then `s` on the host when you're ready to share. A new viewer can see
recent output from before the shortcut. Wrapper can't take over a program
that started outside a Wrapper session.

## Review an edit on another device

1. Give the agent a task with a stopping point. For example: “Find the
   failing date parser test. Show me the proposed change before you edit.”
2. Open the shared session in the viewer, or run `wrapper attach --remote work`
   on the laptop if you [named your host `work`](remote-share.md#pair-another-computer).
   Don't launch a second agent.
3. Read the proposed change and the agent's permission prompt. Respond using
   the same keys you'd use on the host. Both screens show the response.
4. Close the phone view or press `Ctrl+\` then `d` on the laptop. Check the
   result on the host. Press `Ctrl+\` then `u` there to keep working privately.

If the diff wraps at phone width, detach the phone or open it on a wider
display before deciding. The terminal fits the smallest attached display.

## See which agent waits

With several agents running, the session list can say which one needs you.
Wrapper can't read that from the screen, so the agent tells it. For Claude
Code, from v0.6.0 on:

```bash
wrapper setup claude
```

This adds two [hooks](https://code.claude.com/docs/en/hooks) to
`~/.claude/settings.json` and leaves the rest of the file as it is. Start a new
Claude Code session afterwards. `wrapper setup claude --remove` takes them out.
On v0.5.0, add them yourself:

```json
{
  "hooks": {
    "Notification": [
      {
        "matcher": "permission_prompt|idle_prompt|elicitation_dialog|agent_needs_input",
        "hooks": [{ "type": "command", "command": "wrapper notify --state waiting || true" }]
      }
    ],
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "wrapper notify --state working || true" }] }
    ]
  }
}
```

Version 0.3.0 of the iPhone and iPad app shows **Waiting for you** next to that
session, and
[`wrapper status --json`](../reference/cli.md#json-output) has it for scripts.
Typing into the session takes the mark away. `|| true` keeps the hooks quiet
when Claude Code runs outside Wrapper. Another agent can do the same: have it
run `wrapper notify --state waiting` when it needs you.

## Get a notification on your phone

From v0.6.0 on the computer and version 0.4.0 of the iPhone and iPad app, a
waiting agent can notify the phone while the app is closed.

1. [Set up the agent](#see-which-agent-waits) so that it tells Wrapper.
2. In the app, open **Settings** and turn on **Notifications**. Allow them when
   iOS asks.
3. Open each paired computer once, so that it learns where to send them.

The notification names the computer and the session, for example
"claude is waiting for you" from cans-macbook. It comes only while the app has no
connection to that computer, and at most six times a minute.

Your computer seals that text with a key that only the phone has. It sends the
sealed text to a relay at `wrapper.sh`, which passes it to Apple. The relay
and Apple can't read it, and the relay stores nothing. Terminal content never
takes this path. See [Security and privacy](../configuration/security.md#notifications).

To send none from a computer, set
[`"push": "off"`](../configuration/environment.md#settings-file) there.
`wrapper devices` shows which devices asked for notifications.

## Decide who can approve

Anyone who can type can answer an approval prompt. The agent receives
ordinary terminal input. It can't tell which device approved the action.
Use the agent's own permission settings to control what it can do.

For a spectator, [pair a view-only device](devices.md#let-someone-watch).
Leave guest typing off. A single-command session limits how long the
terminal stays open; it doesn't sandbox the agent or its commands.

## Reach it away from your desk

- [Set up and test the connection](away-from-home.md) before you leave. Turn on [notifications](#get-a-notification-on-your-phone) to hear when an agent waits.
- Keep the host awake and its terminal open. On macOS,
  `caffeinate -i wrapper share` prevents idle sleep during the session.
  Closing the lid can still put a laptop to sleep.
- To let your laptop sleep, start the work on an
  [always-on Linux host](linux-remote.md) inside tmux.

## Privacy

Wrapper encrypts the terminal between the host and your paired device.
The agent's connection to its provider is separate. Depending on your
agent's settings, it may send prompts, code, files, and command output to
that provider. Anything it prints can also reach every viewer of the session.
See [Security and privacy](../configuration/security.md).

Wrapper is not affiliated with Anthropic, OpenAI, or other AI providers.
