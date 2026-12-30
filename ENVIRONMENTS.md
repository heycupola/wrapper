# Environments

Wrapper has no hosted backend and no database. The website has two hosted
services, both functions in Vercel. The
[mailing list](apps/web/README.md#mailing-list) is three functions and one
secret, `RESEND_API_KEY`. The
[notification relay](apps/web/README.md#notification-relay) is one function
with Apple's and Google's keys. It stores nothing. "Environment" means two things here: how one `wrapper`
binary separates normal use from development, and which static artifacts the
project publishes.

## Runtime: normal and development

`WRAPPER_ENV` selects the mode. Variables must be exported by your shell.

|                   | Normal (unset)            | `WRAPPER_ENV=development` or `test` |
| ----------------- | ------------------------- | ----------------------------------- |
| State directory   | `~/.local/state/wrapper/` | `~/.local/state/wrapper-dev/`       |
| Config directory  | `~/.config/wrapper/`      | `~/.config/wrapper-dev/`            |
| Gateway port      | `9727`                    | `9728`                              |
| Default log level | `warn`                    | `info`                              |

`XDG_STATE_HOME` and `XDG_CONFIG_HOME` replace `~/.local/state` and `~/.config`
when set to absolute paths. Development mode never reads or writes a real
installation's sessions, pairings, or settings.

Other variables (`WRAPPER_GATEWAY_PORT`, `WRAPPER_PREFIX`, `WRAPPER_LOG`,
`NO_COLOR`, and more) are listed in
[`apps/docs/src/configuration/environment.md`](./apps/docs/src/configuration/environment.md).

## Published artifacts

| Artifact      | Source       | Build                                  | Output             | Public location                       |
| ------------- | ------------ | -------------------------------------- | ------------------ | ------------------------------------- |
| CLI binaries  | `apps/cli`   | `cargo build --release --locked -p wrapper`, then `cargo xtask package target/release/wrapper` per target | archives, Linux packages and SHA-256 manifests | GitHub Releases |
| Website       | `apps/web`   | `make -C apps/web build` (Astro)       | `apps/web/public/` | `https://wrapper.sh`                  |
| Installers | `apps/cli/scripts/install.{sh,ps1}` | part of the website build | `/install`, `/install.sh`, `/install.ps1` | `https://wrapper.sh` |
| Documentation | `apps/docs`  | `mdbook build apps/docs` (mdBook 0.5.4) | `apps/docs/book/` | `https://docs.wrapper.sh`             |

Release targets: `darwin-arm64`, `darwin-x86_64`, `linux-arm64`,
`linux-x86_64`. Windows uses Linux inside WSL 2.

The website and the documentation are static files. They build without
environment variables or analytics, and any static file host can serve them. Only
the mailing list and the notification relay need Vercel. Rebuild the website when either installer changes. Use the
[preview target](apps/web/README.md#local-download-preview) only for local
testing; its output includes unsigned binaries and a copy of the docs.

## Local checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
mdbook build apps/docs
make -C apps/web build
cargo xtask check-sites
```
