# Wrapper Classic

**Wrapper Classic** is the older, account-based CLI: release **v0.2.4** and
earlier. It is deprecated and has no planned updates. The rest of these docs
cover the local-first CLI that replaces it.

Classic keeps its original MIT license. Its source, archives and docs stay
available at the pinned tag:

- [Source and MIT license at `v0.2.4`](https://github.com/heycupola/wrapper/tree/v0.2.4)
- [v0.2.4 release archives and checksums](https://github.com/heycupola/wrapper/releases/tag/v0.2.4)
- [Classic docs at `v0.2.4`](https://github.com/heycupola/wrapper/tree/v0.2.4/apps/docs)
- [All earlier releases](https://github.com/heycupola/wrapper/releases)

Classic signs in to a hosted account service and connects through a hosted
relay. Nobody guarantees that these services stay available. They can change
or stop without notice.

## Identify Classic

Local-first releases start at **v0.3.0**. Some early previews reported the
same version number as Classic. Check the command list:

```bash
wrapper --help
```

| `wrapper --help` lists                    | You have        |
| ----------------------------------------- | --------------- |
| `auth` and `telemetry`                    | Classic         |
| `pair`, `devices`, `remote` and `gateway` | Local-first CLI |

`which -a wrapper` lists every copy on your `PATH`. The first one runs.

## Try the local-first CLI next to Classic

You can test the new CLI without changing Classic or its files. Keep Classic
installed, put the new binary somewhere else, and run it by its full path with
`WRAPPER_ENV=development`:

1. [Build from source](installation.md#build-from-source) without installing:

   ```bash
   cargo build --release --locked -p wrapper
   next="$PWD/target/release/wrapper"
   ```

   A [release archive](installation.md#manual-installation) extracted in its
   own folder works too: set `next` to its `bin/wrapper`. Do not use the
   install script, Homebrew or `cargo install` for this test: they put a
   second `wrapper` in Classic's place or on your `PATH`.
2. Check it, then share:

   ```bash
   WRAPPER_ENV=development "$next" --help
   WRAPPER_ENV=development "$next" share
   ```

In development mode the new CLI:

- keeps its state and config in `wrapper-dev` directories, apart from
  Classic's `~/.local/state/wrapper` and `~/.config/wrapper`;
- runs its gateway on port `9728`;
- writes `wrapper install` and `wrapper uninstall` changes to a test file in
  that state directory, not to your shell config.

If you ran Classic's `wrapper install`, the new CLI refuses to start inside
those terminals ("already inside a Wrapper session"). For the test, use a
terminal window whose profile sets `WRAPPER_DISABLE=1`.

Devices you pair in development mode stay paired only there. Pair them again
after you switch.

## Switch from Classic

1. Exit your Classic sessions.
2. Install the local-first CLI with one of the
   [install options](installation.md#install-options). Check it with
   `wrapper --help`.
3. Pair each device again with [`wrapper pair`](remote-share.md#pair-a-device).
   Accounts, sign-ins and relay links do not carry over. Phones need a
   [direct-pairing viewer](mobile-viewer.md#availability).

| Classic command                      | Local-first replacement                                      |
| ------------------------------------ | ------------------------------------------------------------ |
| `wrapper auth login`                 | [`wrapper pair`](remote-share.md#pair-a-device)              |
| `wrapper attach --relay`, `--code`   | [`wrapper remote add` and `wrapper attach --remote`](remote-share.md#pair-another-computer) |
| `wrapper telemetry`                  | None. The local-first CLI collects no telemetry              |

## Your Classic data

The new CLI ignores Classic's `auth.json` and leaves its `sessions.json`
untouched. It uses `sessions-direct.json` instead, so even a shared Classic
terminal is not exposed to a newly paired phone. Early Rust previews used
the old registry too. Finish those sessions and stop the old gateway with
`wrapper gateway stop` before upgrading, then start new sessions.

Both installers target `~/.wrapper/bin`, and both CLIs use the same state
and config directories and marked block in your shell config. Keep your
settings and the Classic PTY helper if you may go back. Do not run the full
cleanup in [Uninstall](installation.md#uninstall).

## Stay on Classic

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
- **Install script:** `https://wrapper.sh/install` installs the local-first
  CLI. To reinstall Classic, use the installer from the tag with the version
  pinned:

  ```bash
  curl -fsSL https://raw.githubusercontent.com/heycupola/wrapper/v0.2.4/apps/cli/scripts/install.sh | WRAPPER_VERSION=v0.2.4 bash
  ```

Classic archives also contain a PTY helper. The
[manual installation](installation.md#manual-installation) steps on this site
do not apply to them. Follow the Classic docs at the tag instead.
