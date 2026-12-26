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

## Keep the interface free of slop

Check every screen, page and message you add or change against this list. It
comes from ["How to unslop your UI"](https://x.com/gkurttech/status/2136014514784989589).

1. No colored left borders. Use space, or one plain surface.
2. Delete extra text: a sentence that repeats its title, its label or the
   control next to it. No small label above a heading.
3. Never open a modal from a modal. Push the next step, or close the first one.
   A system confirmation and the full-screen QR scanner are the exceptions.
4. Write plain copy. A heading names the thing, it is not a slogan. The
   welcome headline is the one exception.
5. When you are done, look at the screen again and delete more.
6. Badges are for exceptions, such as "View only". The normal state has none.
7. No layout shift. Reserve the space for anything that loads later. Do not
   set a text width in `ch`: it changes when the web font loads.
8. A row or card that leads somewhere is clickable everywhere, not only on its
   link.
9. Before you design a screen, look at how real, established apps solve it.
10. One loading state per screen, in the shape of what it stands in for.

A deleted string goes in all 20 languages, in the same change.
