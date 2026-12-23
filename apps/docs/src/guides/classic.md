<!-- description: Move from the account-based Wrapper Classic v0.2 to direct device pairing in v0.3. What changes, what doesn’t transfer, and how to run both. -->

# Migrate from Wrapper Classic

Wrapper v0.3.0 replaces accounts and hosted relay codes with direct device
pairing. **Live sessions, sign-ins, and relay links don't transfer.** Finish
your existing work before switching, or [try both versions side by side](#try-the-local-first-cli-next-to-classic).

## Identify Classic

Both executables are named `wrapper`. Check the one your shell actually runs:

```bash
command -v wrapper
wrapper --version
wrapper --help
```

| Commands in help | Version |
| --- | --- |
| `auth` and `telemetry` | Wrapper Classic, v0.2.4 and earlier. Deprecated. |
| `pair`, `devices`, `remote`, and `gateway` | Local-first Wrapper, released as v0.3.0. |

Some early previews shared a version number with Classic. Use the command
list to distinguish them. `which -a wrapper` shows other copies on `PATH`.

## Switch from Classic

1. Save your work, finish Classic sessions, and keep your settings. If you
   used Classic's automatic wrapping, run `wrapper uninstall` **with the
   Classic binary** before replacing it. Open a fresh, unwrapped terminal.
2. [Install the current CLI](installation.md#install-options) on the host
   and each computer you'll connect from. Rerun the checks above. Confirm
   `pair` appears on both ends.
3. In the project directory, run `wrapper share`. For a first connection
   over Wi-Fi or a VPN, decline the optional tunnel.
4. Pair your own [iPhone or iPad](mobile-viewer.md#availability) or
   [another computer](remote-share.md#pair-another-computer). The older
   sign-in viewer can't use the QR code. Add each additional device from
   a private host terminal with `wrapper pair`.
5. Verify the name and role of each device with `wrapper devices`. If you
   want new shells wrapped automatically, [preview the new startup block](installation.md#optional-wrap-every-new-terminal).

### What replaces each command?

| Classic | Local-first Wrapper |
| --- | --- |
| `wrapper auth login` | Pair each device once on the host with `wrapper pair`. |
| `wrapper auth whoami` | No account. Inspect the host's `wrapper devices` list. |
| `wrapper auth logout` | [Revoke a device](devices.md#revoke-a-device) to remove its access. |
| `wrapper attach --relay` and `--code` | On the other computer, `wrapper remote add - --name work` once, then `wrapper attach --remote work` to return. |
| `wrapper telemetry` | No replacement. The CLI collects no telemetry. |

`wrapper attach` still joins a local session. `Ctrl+\` then `u` still
stops sharing, but it leaves the device paired. All paired devices can
open all sessions you share. Read [Devices and guests](devices.md) before
inviting someone else.

## Try the local-first CLI next to Classic

Keep Classic on your `PATH`. Don't use the normal installer for this test.
It can replace a Classic installation. Instead, from a checkout of the Rust
workspace, [build without installing](../development/setup.md#build-and-run):

```bash
cargo build --release --locked -p wrapper
next="$PWD/target/release/wrapper"
```

Alternatively, [verify and extract an archive](installation.md#manual-installation)
in its own directory. Stop before copying the executable to your `PATH`.
In that directory, set `next="$PWD/bin/wrapper"`.

Use the explicit path and [development mode](../configuration/environment.md#development-mode)
for every test command:

```bash
WRAPPER_ENV=development "$next" --help
WRAPPER_ENV=development "$next" share
```

If Classic wraps every new terminal, set `WRAPPER_DISABLE=1` in your
terminal profile before opening the test shell. Don't start a new Wrapper
host inside an existing session.

The test CLI uses `wrapper-dev` config and state directories, gateway port
`9728` by default, and test shell profiles. Devices paired here will need to
pair again after you switch to normal mode.

## Your Classic data

The current CLI ignores Classic's `auth.json` and `sessions.json`. It uses
`sessions-direct.json`, so a Classic session can't appear on a newly paired
device. If you used an early Rust preview, finish its sessions and stop its
gateway with `wrapper gateway stop` before updating.

Both versions use the same normal config and state directories, the same
shell startup markers, and the same script install path. Keep those
directories and the Classic PTY helper if you might go back. Removing the
current executable doesn't delete the old data.

## Stay on Classic

Classic has no planned updates. Its hosted sign-in and relay services may
stop working. The [v0.2.4 source and MIT license](https://github.com/heycupola/wrapper/tree/v0.2.4),
[release archives and checksums](https://github.com/heycupola/wrapper/releases/tag/v0.2.4),
and [original docs](https://github.com/heycupola/wrapper/tree/v0.2.4/apps/docs)
remain available. The [current source license](https://wrapper.sh/license/)
doesn't change those MIT grants.

- **Homebrew:** `brew install heycupola/tap/wrapper` now installs the
  local-first CLI, and `brew upgrade` replaces a Classic copy installed from
  that formula. To keep that copy, run `brew pin heycupola/tap/wrapper` before
  you upgrade.
- **Versioned formula:** `heycupola/tap/wrapper@0.2` is Classic v0.2.4. It
  stays off your `PATH` so it won't replace the new CLI:

  ```bash
  brew install heycupola/tap/wrapper@0.2
  "$(brew --prefix heycupola/tap/wrapper@0.2)/bin/wrapper" --help
  ```

- **Manual download:** use the [Classic downloads](https://wrapper.sh/classic/#classic-downloads)
  and keep the included PTY helper with the executable. Today's installer
  refuses Classic releases, and the single-binary archive steps don't apply.
