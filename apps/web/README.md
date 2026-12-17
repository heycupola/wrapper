# wrapper.sh

Static site built by [Zola](https://www.getzola.org/) 0.23.6. The horizontal
desktop layout, mobile and reduced-motion layout, light theme and paired
terminal examples use HTML and CSS. The published page has no executable
scripts. FAQ text and structured data both come from `content/_index.md`.

From the workspace root, with Zola and mdBook 0.5.4 on `PATH`:

```sh
make -C apps/web serve    # local preview, including Zola's live reload
make -C apps/web build    # production site in apps/web/public/
mdbook build apps/docs
cargo xtask check-sites   # offline links, anchors, images and installer checks
```

Set `ZOLA=/path/to/zola` to use another binary. Only `build` copies the CLI
installer to `/install` and `/install.sh`. Do not maintain separate copies.
See the [brand guide](../../packages/brand/BRAND.md) for the SVGs, social
images and bundled typefaces.

## Publishing checklist

- Publish a verified single-binary CLI release **before** changing the
  published installer. See [operations](../../OPERATIONS.md).
- Have the owner review the support, privacy and terms pages before publishing.
  Keep the iOS availability statement in sync with the private viewer.
- Publish `public/` at the domain root. For Vercel, use `apps/web` as the
  project root and include sources outside that directory so the build can
  read `../cli/scripts/install.sh`. `make build-linux` downloads the pinned
  x86_64 Linux Zola release and verifies its SHA-256 before running it.
- For another static host, apply `static/_headers` or equivalent headers.
  Both installer URLs must serve the unmodified script as plain text.
