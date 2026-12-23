# Wrapper

## Verify locally before you push

This repository is public, so GitHub's standard runners are free here. The time
is still shared, and a red run that a local check would have caught helps nobody.

- Before every push, run what the pre-push hook runs
  (`lefthook install` once): `cargo fmt --all -- --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace`. For `apps/web` or `apps/docs`, also
  `make -C apps/web build`, `mdbook build apps/docs` and `cargo xtask check-sites`. CI is the last check, not the first one.
- Never skip the hooks (`--no-verify`, `LEFTHOOK=0`). If a check cannot run on
  your machine, say in the pull request which one and why.
- Collect changes and push once. Do not push to see whether CI passes.
- When a run fails, read its log and reproduce the failure locally before you
  push again. Do not just start it again.
- Do not add temporary workflows, or workflows that run on every push to a work
  branch. Ask the owner before you add a job on macOS or Windows, or start a run
  that takes more than about 10 minutes, and say what it costs.
