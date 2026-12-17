# Environments

Wrapper has no hosted backend, so there are no server environments, deploy
secrets, or databases. "Environment" means two things here: how one `wrapper`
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
| CLI binaries  | `apps/cli`   | `cargo build --release --locked -p wrapper`, per target | release archives and `checksums.txt` | GitHub Releases |
| Website       | `apps/web`   | `make -C apps/web build` (Zola)        | `apps/web/public/` | `https://wrapper.sh`                  |
| Install script | `apps/cli/scripts/install.sh` | part of the website build | `/install`, `/install.sh` | `https://wrapper.sh/install`  |
| Documentation | `apps/docs`  | `mdbook build apps/docs` (mdBook 0.5.4) | `apps/docs/book/` | `https://docs.wrapper.sh`             |

Release targets: `darwin-arm64`, `darwin-x86_64`, `linux-arm64`,
`linux-x86_64`.

The website and the documentation are static files. They need no server code,
environment variables, cookies, or analytics, and any static file host can serve
them. The website serves the install script as it was when the site was
built, so rebuild and republish the site after the script changes.

## Local checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
mdbook build apps/docs
make -C apps/web build
cargo xtask check-sites
```
