# Wrapper documentation

Source for [docs.wrapper.sh](https://docs.wrapper.sh), built with
[mdBook](https://rust-lang.github.io/mdBook/) 0.5.4 from plain Markdown.
Start with the [quick start](src/introduction.md) or [all chapters](src/SUMMARY.md).

## Preview locally

Run from the repository root:

```bash
cargo install --locked --version 0.5.4 mdbook
mdbook build apps/docs    # writes apps/docs/book/
mdbook serve apps/docs    # preview at http://localhost:3000
```

- `src/` holds the pages. `src/SUMMARY.md` defines the sidebar and page
  order. The website also reads it to build `wrapper.sh/llms.txt`.
- Distinguish the **host** from the **attached terminal** in examples.
  Use separate code blocks when a prompt needs input. Keep pairing links,
  device credentials, and real user paths out of examples.
- Check commands against the current Rust CLI. Keep old sign-in and relay
  workflows in the [Classic migration guide](src/guides/classic.md).
- A page starts with an HTML comment that holds its `description` for search
  results and link previews, and an optional `title` where the chapter name
  alone doesn't say enough. `cargo xtask docs-meta` writes both into the
  built page, adds its canonical address, and writes `sitemap.xml` and
  `robots.txt`. It fails when a page has no description.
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

## Verify links

Build both sites before checking links. This catches references from the
website and generated Markdown to renamed chapters and missing anchors.

```bash
mdbook build apps/docs
cargo xtask docs-meta
make -C apps/web build
cargo xtask check-sites
```

For changes to pairing or shell examples, run
`cargo test --locked -p wrapper --test workflow`. The standard tests use
temporary homes and loopback, without a real viewer or tunnel.

## Publishing

[`.github/workflows/docs.yml`](../../.github/workflows/docs.yml) builds the
book with the same verified mdBook as CI and publishes it to GitHub Pages
whenever a push to `main` changes `apps/docs/`. It can also be started by
hand from the Actions tab. The custom domain is a repository setting (Pages),
and the `docs` DNS record is a CNAME to `heycupola.github.io`. Pages sends
no custom headers, so the book must keep loading nothing from other hosts.
