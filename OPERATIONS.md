# Operations

Wrapper runs entirely on its users' computers. The maintainers operate no
servers, databases, relays, accounts, payments, or analytics. There is no
production service to monitor, back up, or restore, and no user data held by
the project.

What remains for maintainers is keeping the published artifacts trustworthy.

## What the project publishes

| Item                 | Where                                  | What can go wrong                          |
| -------------------- | -------------------------------------- | ------------------------------------------ |
| Release archives and `checksums.txt` | GitHub Releases for `heycupola/wrapper` | A wrong or tampered asset            |
| Install script       | `https://wrapper.sh/install` and `/install.sh` | A script that does not match the repository |
| Website              | `https://wrapper.sh`                   | Domain, DNS, or TLS lapses                 |
| Documentation        | `https://docs.wrapper.sh`              | Domain, DNS, or TLS lapses; stale pages    |

Users' sessions do not depend on any of these. If the website is down, existing
installations keep working; only new installs and updates are affected.

## Releases

1. Make sure `cargo fmt --all -- --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`, and
   `cargo test --workspace --locked` pass on the release commit.
2. Set a new `[workspace.package]` version in `Cargo.toml` and update
   `Cargo.lock`. The dry run builds `cargo build --release --locked -p wrapper`
   on native `darwin-arm64`, `darwin-x86_64`, `linux-arm64` and `linux-x86_64`
   runners. `cargo xtask package target/release/wrapper` checks the architecture,
   packages exactly `bin/wrapper` and smoke-tests the extracted CLI.
3. `cargo xtask checksums` checks all four archives in `dist/`. The release
   workflow on `main` publishes the archives and `checksums.txt`, then checks
   the GitHub digests before updating the Homebrew tap. With no previous
   workspace version the automatic release is skipped. Publish the first
   single-binary version before deploying the matching install script.
4. Check the published release with the install script on a clean machine for
   at least one macOS and one Linux target:

   ```bash
   curl -fsSL https://wrapper.sh/install | WRAPPER_VERSION=v0.3.0 bash
   wrapper --version
   ```

Never replace an asset of a published release in place. Publish a new version
instead.

## Domains

Keep `wrapper.sh` and `docs.wrapper.sh` registered, with DNS and TLS
certificates renewed well before they expire. Losing a domain lets someone else
serve a fake install script, so treat it as a security matter.

## Incidents

Possible incidents are a compromised release asset, a modified install script,
a lost domain, or a leaked maintainer credential (GitHub, domain registrar, or
static host).

1. Contain: delete or mark the affected release as broken, take the bad script
   offline, and revoke the leaked credential.
2. Tell users: publish a GitHub security advisory that says which versions or
   downloads are affected and what to do.
3. Fix: publish a new, verified release, and check that the install script
   matches the repository again.
4. Write down what happened and what changed, without secrets.

Vulnerabilities are reported and handled as described in
[`SECURITY.md`](./SECURITY.md).

## Credentials

Keep the list of people with access to the GitHub organization, the domain
registrar, and the static host private and short. Use hardware-backed two-factor
authentication, and remove access when someone leaves.
