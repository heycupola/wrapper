# `docs`

Source for [docs.wrapper.sh](https://docs.wrapper.sh), built with
[mdBook](https://rust-lang.github.io/mdBook/) 0.5.4 from plain Markdown.

```bash
cargo install --locked --version 0.5.4 mdbook
mdbook build apps/docs    # writes apps/docs/book/
mdbook serve apps/docs    # preview at http://localhost:3000
```

- `src/` holds the pages. `src/SUMMARY.md` defines the sidebar and page order.
- `theme/` holds the template, styles, and favicons. It matches
  [wrapper.sh](https://wrapper.sh/) and
  [`packages/brand/BRAND.md`](../../packages/brand/BRAND.md): Cal Sans
  headings, Manrope text, Geist Mono code, and a neutral palette that follows
  the system light or dark setting (there is no theme switch). It loads no
  external assets: no CDN, no analytics. Search works with pasted text and
  mobile keyboards as well as typed input. The fonts live in `src/fonts/`;
  refresh them, the marks and social images from the workspace
  root with `cargo xtask brand`.
- `book.toml` sets redirects for removed pages and renamed sections. Keep
  existing page paths stable; other sites link to them.
- Social previews use `src/og-docs.png` (1200 × 630), served at
  `https://docs.wrapper.sh/og-docs.png`.

## Publishing

[`.github/workflows/docs.yml`](../../.github/workflows/docs.yml) builds the
book with the same verified mdBook as CI and publishes it to GitHub Pages
whenever a push to `main` changes `apps/docs/`. It can also be started by
hand from the Actions tab. The custom domain is a repository setting (Pages),
and the `docs` DNS record is a CNAME to `heycupola.github.io`. Pages sends
no custom headers, so the book must keep loading nothing from other hosts.
