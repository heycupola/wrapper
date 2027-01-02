# Release notes

## 0.7.0

### Added

- See [what waits for you](apps/docs/src/guides/ai-coding.md#see-which-agent-waits) on all your computers: which agent, since when, and for what. Wrapper reads it from the screen of Claude Code, Codex, Gemini CLI, OpenCode and Copilot CLI, with nothing to set up. The list on a phone needs version 0.5.0 of the iPhone and iPad app.
- [`wrapper waiting`](apps/docs/src/reference/cli.md#see-what-waits) lists the same in a terminal, with `--json` for scripts.
- [Answer an agent from your phone](apps/docs/src/guides/ai-coding.md#answer-from-your-phone), on the notification or in the app. The whole command is shown, and the answer is typed only while that question is still on the screen. Needs version 0.5.0 of the iPhone and iPad app.

### Changed

- The host reads the screen of these agents while they are in the foreground, never at a password prompt. [Security and privacy](apps/docs/src/configuration/security.md#what-an-agent-asks) says what is kept and who gets it.
- A sealed notification to an owner's phone can hold the short command an agent asks to run. The relay and Apple can't read it. [Security and privacy](apps/docs/src/configuration/security.md#answers-from-a-phone) has the rules.

## 0.6.0

### Added

- Get a [notification on your phone](apps/docs/src/guides/ai-coding.md#get-a-notification-on-your-phone) when an agent waits and the app is closed. Turn it on in the app, from version 0.4.0 of the iPhone and iPad app. Your computer seals the text, so the relay that passes it to Apple can't read it.
- `wrapper setup claude` adds the two Claude Code hooks that tell Wrapper when it waits. `--remove` takes them out.
- `wrapper devices` shows which devices asked for notifications.
- Turn notifications off on a computer with [`"push": "off"`](apps/docs/src/configuration/environment.md#settings-file), or point it at your own relay.

### Changed

- Notifications are the first thing in Wrapper that passes through a server we run. Terminal content still never does. [Security and privacy](apps/docs/src/configuration/security.md#notifications) says what the relay and Apple get.

## 0.5.0

### Added

- Paired devices follow the screen on [slow and unreliable networks](apps/docs/src/reference/transports.md#slow-and-unreliable-networks). They skip old redraws and get the current screen after a drop. Both sides need this version. The iPhone and iPad app needs 0.3.0.
- `wrapper attach --remote` [reconnects by itself](apps/docs/src/reference/cli.md#attach) when the connection drops.
- Characters you type on a paired computer appear right away on a slow connection, except at a password prompt.
- See [which agent waits for you](apps/docs/src/guides/ai-coding.md#see-which-agent-waits) with `wrapper notify --state waiting` and `wrapper status --json`.
- Measure a slow network yourself with [`cargo xtask net`](apps/docs/src/reference/transports.md#measure-it).

### Changed

- A device can scroll back through at least the last 5,000 lines of a session.

## 0.4.0

### Added

- List paired computers with `wrapper remote list` and forget one with `wrapper remote remove`.
- Read sessions, devices and paired computers from scripts with [`--json`](apps/docs/src/reference/cli.md#json-output).
- Complete commands and options with [Tab](apps/docs/src/reference/cli.md#tab-completion) in Bash, Zsh and fish.

### Fixed

- `brew install` and `brew upgrade` no longer stop when the Mac's Command Line Tools are outdated.
- Sharing no longer fails with "gateway log must be private" when an existing log has wider permissions. Wrapper corrects them.

## 0.3.0

### Added

- Pair an [iPhone or iPad](apps/docs/src/guides/mobile-viewer.md) or [another computer](apps/docs/src/guides/remote-share.md) directly, then [follow a coding agent](apps/docs/src/guides/ai-coding.md) or any other shared terminal.
- [Pair a guest with `wrapper pair --view-only`](apps/docs/src/guides/devices.md), allow typing for one session, and revoke the device when you're done.
- [Choose a network path](apps/docs/src/reference/transports.md): the local network, a VPN, a configured host, or an optional temporary Cloudflare tunnel.
- Choose a [macOS or Linux archive, standalone DEB or RPM, or Windows via WSL 2](apps/docs/src/guides/installation.md).
- Run `wrapper license` to read the terms shipped with the binary.

### Changed

- **Breaking:** Sign-in and relay codes do not transfer. [Finish your old sessions and pair each device again](apps/docs/src/guides/classic.md#switch-from-classic).
- The local-first code is [source-available](LICENSE) under the Wrapper Source License 1.0 from Cupola Labs, LLC. Existing MIT grants are unaffected.

### Fixed

- The new gateway uses `sessions-direct.json` and leaves Classic's session list untouched. Restart sessions from early Rust previews after upgrading.

### Removed

- The CLI no longer uses a Wrapper account, hosted relay, or telemetry. See the [command replacements](apps/docs/src/guides/classic.md#switch-from-classic).

### Deprecated

- [Wrapper Classic v0.2.4](https://github.com/heycupola/wrapper/releases/tag/v0.2.4) remains available with its original downloads, documentation and MIT license. Availability of its hosted services is not guaranteed.
