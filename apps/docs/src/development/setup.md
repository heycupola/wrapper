<!-- title: Build Wrapper from source -->
<!-- description: Build and test the Wrapper CLI from source with Rust, without replacing the copy on your PATH. -->

# Build from source

Build and test `wrapper` without replacing the copy on your `PATH`. To run
a release instead, see [Install the CLI](../guides/installation.md).

## Requirements

- macOS or Linux, including [WSL 2](../guides/windows.md).
- Rust 1.89 or later, available through [rustup](https://rustup.rs/).
- A C compiler: Xcode Command Line Tools on macOS or `build-essential`
  on Debian and Ubuntu.

The CLI doesn't need Bun, a database, or a hosted service. The iOS viewer
is a separate project. Two CLI processes are enough to test pairing.

## Build and run

From the root of the [local-first repository](https://github.com/heycupola/wrapper),
where `Cargo.toml` and `Cargo.lock` live:

```bash
cargo build --release --locked -p wrapper
./target/release/wrapper --version
./target/release/wrapper --help
```

Use the explicit path in the examples below. `wrapper` alone might run a
different installed release.

## Manual check

In **terminal A** at the repository root:

```bash
WRAPPER_ENV=development ./target/release/wrapper run -- sh
```

In **terminal B** at the same root:

```bash
WRAPPER_ENV=development ./target/release/wrapper status
WRAPPER_ENV=development ./target/release/wrapper attach
```

Check that `status` shows `local`. Type `pwd` in B. Both terminals should
show the same result. In B, use `Ctrl+\` then `d` to detach. In A, run
`exit` to end the shell.

[Development mode](../configuration/environment.md#development-mode) uses
`wrapper-dev` directories, gateway port `9728` by default, and test shell
profiles. Use it on **every** CLI invocation in the check. A debug build
by itself doesn't select development mode.

## Checks

To exercise pairing without a phone or external network, run the workflow
tests:

```bash
cargo test --locked -p wrapper --test workflow
```

The two-computer test uses temporary home directories and loopback. It
pairs a device, exchanges terminal input and output, revokes the owner,
pairs a view-only device, then checks guest typing and unsharing.

For a full workspace change, run:

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

## Documentation

Edit Markdown in `apps/docs/src/`. `SUMMARY.md` controls both the sidebar
and the website's `llms.txt` documentation index. Preserve existing URLs
and section links. Add redirects to `apps/docs/book.toml` if a link moves.

Use [mdBook 0.5.4](https://github.com/rust-lang/mdBook/releases/tag/v0.5.4)
to match the published site:

```bash
cargo install --locked --version 0.5.4 mdbook
mdbook build apps/docs
mdbook serve apps/docs
```

Open `http://localhost:3000` to preview. The static output is in
`apps/docs/book/`. Keep fonts, styles, and scripts local.

## Website

The website uses [Astro](https://astro.build/) and [Bun](https://bun.sh/).
After building the book, build the website and check both outputs together:

```bash
make -C apps/web build
cargo xtask check-sites
```

The checker follows local links and anchors across `apps/web/public/` and
`apps/docs/book/`, including the website's Markdown pages. It also checks
the bundled fonts, social image dimensions, and Bash and PowerShell
installers.

## Protocol changes

Read the [architecture overview](../reference/architecture.md). Change
[`packages/protocol/GATEWAY.md`](https://github.com/heycupola/wrapper/blob/main/packages/protocol/GATEWAY.md)
first and call out the protocol change in the commit message.

## Contributing

Use [Conventional Commits](https://www.conventionalcommits.org) for commit
messages. Report bugs on
[GitHub Issues](https://github.com/heycupola/wrapper/issues). Report security
problems privately, as described in
[Security and privacy](../configuration/security.md#report-a-vulnerability).
