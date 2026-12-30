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
| Linux `.deb` and `.rpm` packages and `linux-packages-checksums.txt` | GitHub Releases for `heycupola/wrapper` | A wrong or tampered package, or one that no longer installs |
| Installers           | `https://wrapper.sh/install`, `/install.sh` and `/install.ps1` | A script that does not match the repository |
| Website              | `https://wrapper.sh`                   | Domain, DNS, or TLS lapses                 |
| Documentation        | `https://docs.wrapper.sh`, GitHub Pages from `main` | Domain, DNS, or TLS lapses; stale pages |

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
   packages exactly `bin/wrapper` and smoke-tests the extracted CLI. On Linux it
   also wraps that same binary as `wrapper-linux-{arm64,x86_64}.deb` with
   `dpkg-deb` (xz, `Depends` from `dpkg-shlibdeps`) and
   `wrapper-linux-{arm64,x86_64}.rpm` with `rpmbuild`, using
   [`packaging/linux/`](./packaging/linux), and checks each package's name,
   version, native architecture, root-owned files and binary digest. The dry
   run then installs, runs and removes the `.deb` with APT on the Ubuntu runner
   and the `.rpm` with DNF in a digest-pinned Fedora container without network.
3. `cargo xtask checksums` checks all four archives in `dist/` and writes
   `checksums.txt`. It repackages each archive as a Homebrew bottle and writes
   `bottle-checksums.txt`. It then checks every Linux package against the binary in
   the matching archive and writes `linux-packages-checksums.txt`.
   `checksums.txt` must keep listing exactly the four archives, because the
   install script and the Homebrew formula rely on it. Without the bottles,
   Homebrew treats the formula as a source build and refuses to install it on a
   Mac with outdated Command Line Tools. The release
   workflow on `main` publishes the archives, the bottles, the Linux packages
   and all checksum files, compares GitHub's package digests with
   `linux-packages-checksums.txt`, then checks the archive and bottle digests before
   updating the Homebrew tap. Development versions such as `0.3.0-dev.1`
   never publish to the stable channel. With no previous workspace version
   the automatic release is skipped: dispatch the first stable release
   explicitly from `main`. Never reuse Classic's `v0.2.4` tag.
   Publish the first single-binary version before deploying its installer.
4. Check the published release with the install script on a clean machine for
   at least one macOS and one Linux target:

   ```bash
   curl -fsSL https://wrapper.sh/install | WRAPPER_VERSION=v0.3.0 bash
   wrapper --version
   ```

   Then check one Linux package of each kind before linking to it. Use `arm64`
   or `x86_64` to match `uname -m`, where `aarch64` means `arm64`:

   ```bash
   base=https://github.com/heycupola/wrapper/releases/download/v0.3.0
   curl -fsSLO "$base/linux-packages-checksums.txt"
   curl -fsSLO "$base/wrapper-linux-x86_64.deb"   # or wrapper-linux-x86_64.rpm
   sha256sum --check --ignore-missing linux-packages-checksums.txt
   sudo apt install ./wrapper-linux-x86_64.deb    # Debian, Ubuntu
   sudo dnf install ./wrapper-linux-x86_64.rpm    # Fedora, RHEL 9+, compatible
   wrapper --version
   ```

   The packages declare the glibc they need (2.34 at the time of writing,
   from the Ubuntu 22.04 runners). They are unsigned files, not an APT
   or DNF repository, so upgrading means installing the newer file. Keep them
   behind `cliRelease` in `apps/web/src/site.ts` until a single-binary
   release has been checked this way. Setting `cliRelease` also emails the
   release's changes to the [mailing list](apps/web/README.md#mailing-list).
5. Verify `install.ps1` on Windows using `-Check` and a WSL 2 distribution,
   then install and run `wrapper share` in a disposable distribution. Confirm
   that the tap, installers and archives are the same release. Verify that
   `wrapper license` matches `LICENSE` and that the corresponding notices
   are present in both Linux packages. Set the tag
   and follow the [website publishing checklist](apps/web/README.md#publishing-checklist).

Never replace an asset of a published release in place. Publish a new version
instead.

## Archived v0.2.4 release

Keep the [v0.2.4 tag](https://github.com/heycupola/wrapper/tree/v0.2.4),
its MIT notice, the [original release files](https://github.com/heycupola/wrapper/releases/tag/v0.2.4),
and the [migration guide](apps/docs/src/guides/classic.md). That release is
not the current CLI: its archives include a separate PTY helper and its
commands sign in to an account. Never point `wrapper.sh/install`, the
PowerShell installer, or `heycupola/tap/wrapper` at it.

The tap job verifies four frozen hashes and keeps
[`wrapper@0.2`](packaging/homebrew/wrapper@0.2.rb) keg-only beside the
current formula. `brew info heycupola/tap/wrapper@0.2` must resolve to
v0.2.4. The current website has no account, billing, or session relay routes. Its
only relay passes [sealed notifications](apps/web/README.md#notification-relay).

## Domains

Keep `wrapper.sh` and `docs.wrapper.sh` registered, with DNS and TLS
certificates renewed well before they expire. Losing a domain lets someone else
serve a fake install script, so treat it as a security matter.

## Incidents

Possible incidents are a compromised release asset, a modified install script,
a lost domain, or a leaked maintainer credential (GitHub, domain registrar,
static host, or Resend).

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
registrar, the static host, and Resend private and short. Use hardware-backed two-factor
authentication, and remove access when someone leaves.
