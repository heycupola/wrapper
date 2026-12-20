# Build from source

## Requirements

- Rust 1.89 or newer, for example through [rustup](https://rustup.rs)
- A C compiler: Xcode Command Line Tools on macOS, `build-essential` on
  Debian and Ubuntu
- macOS or Linux, including [WSL 2](../guides/windows.md)

Nothing else is needed to build or run the CLI.

## Build and run

Start in the root of the local-first checkout containing `Cargo.toml`:

```bash
cargo build --release --locked -p wrapper
```

The binary is `target/release/wrapper`.

Run a development build without touching your real installation:

```bash
WRAPPER_ENV=development cargo run -p wrapper -- share
```

`WRAPPER_ENV=development` moves state and config into `wrapper-dev`
directories, moves the gateway to port `9728`, keeps `wrapper install` away
from your shell config, and logs at `info`. See
[Development mode](../configuration/environment.md#development-mode).

## Checks

Run these before you send a change:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

## Manual check

1. `WRAPPER_ENV=development cargo run -p wrapper -- share`
2. In a second terminal: `WRAPPER_ENV=development cargo run -p wrapper -- attach`
3. Type in either terminal and check that both show it.
4. Detach with `Ctrl+\` then `d`. Unshare with `Ctrl+\` then `u`.
5. Pair a second computer with `wrapper pair` and `wrapper remote add`, then
   run `wrapper attach --remote` there.

## Documentation

These docs are plain Markdown built with [mdBook](https://rust-lang.github.io/mdBook/)
0.5.4. Install it with Cargo, or download a release binary from
[GitHub](https://github.com/rust-lang/mdBook/releases/tag/v0.5.4):

```bash
cargo install --locked --version 0.5.4 mdbook
mdbook build apps/docs    # writes apps/docs/book/
mdbook serve apps/docs    # preview at http://localhost:3000
```

Pages live in `apps/docs/src/`, and `SUMMARY.md` sets the sidebar. The theme in
`apps/docs/theme/` loads no external assets.

## Website

The website at `wrapper.sh` is a static [Astro](https://astro.build) site. It
needs [Bun](https://bun.sh):

```bash
make -C apps/web build    # writes apps/web/public/
```

It also serves the Bash installer at `/install` and `/install.sh` and the
PowerShell installer for WSL at `/install.ps1`.

## Protocol changes

The gateway protocol is specified in `packages/protocol/GATEWAY.md`. Change that
file first, and say so in the commit message.

## Contributing

Use [Conventional Commits](https://www.conventionalcommits.org) for commit
messages. Report bugs on
[GitHub Issues](https://github.com/heycupola/wrapper/issues). Report security
problems privately, as described in
[Security and privacy](../configuration/security.md#report-a-vulnerability).
