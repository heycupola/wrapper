# Release notes

## Local-first CLI (unreleased)

### Added

- Pair a phone or another computer directly, then [follow a coding agent](apps/docs/src/guides/ai-coding.md) or any other shared terminal.
- Choose a [macOS or Linux archive, standalone DEB or RPM, or Windows via WSL 2](apps/docs/src/guides/installation.md) once the matching release is available.
- Run `wrapper license` to read the terms shipped with the binary.

### Changed

- **Breaking:** Sign-in and relay codes do not transfer. [Finish your old sessions and pair each device again](apps/docs/src/guides/classic.md#switch-from-classic).
- The local-first code is [source-available](LICENSE) under the Wrapper Source License 1.0 from Cupola Labs, LLC. Existing MIT grants are unaffected.

### Fixed

- The new gateway uses `sessions-direct.json` and leaves Classic's session list untouched. Restart sessions from early Rust previews after upgrading.

### Deprecated

- [Wrapper Classic v0.2.4](https://github.com/heycupola/wrapper/releases/tag/v0.2.4) remains available with its original downloads, documentation and MIT license. Availability of its hosted services is not guaranteed.
