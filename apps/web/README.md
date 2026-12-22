# wrapper.sh

Static site built with [Astro](https://astro.build/). Every page is
prerendered HTML. Native controls and CSS handle the install options and
FAQ. `static/os.js` selects the install tab for this computer.
`static/demo.js` handles copying and runs the shortcut exercise. The FAQ
and its structured data share one source, `src/questions.ts`.
There is no live shell or external script.

The home page ships in 20 languages. `/` is US English. Other languages
live at `/<language>/`. On the first visit the site follows the browser
language, which follows the operating system. An unknown language stays
on US English. Choosing a language in the header stores `wrapper_lang`.
The CLI and the docs stay in US English.

The landing page plays three simulated sessions once: approving an edit in
Claude Code, replying to Codex and following a deployment. `static/player.js`
keeps the computer and phone in sync and pauses offscreen. With reduced motion
enabled, use the playback control to switch between the prompt and the outcome.
Without JavaScript, the first prompt and installation options remain visible.

Choose a computer at `/#install` to change the preview, keyboard and install
methods. The iOS viewer has its own section at `/#viewer`.

Practice sharing with a guest at `/#access`. Press Control and backslash
together, release both, then press `S` to share. Repeat the prefix before
`W` to toggle typing or `U` to disconnect. You can also tap a complete
shortcut or individual keys. Escape cancels the prefix. Reset returns the
preview to the owner examples.

Every page has a Markdown twin for language models: `/index.md` for the home
page, `/<page>.md` for the others and a site index at `/llms.txt`. They are
built from the same data as the HTML, so they change with it. The switch in
the footer shows the twin in place. `static/view.js` fetches it on demand and
stores nothing. Without JavaScript the switch is a link to the file.

From the workspace root, with Bun and mdBook 0.5.4 on `PATH`:

```sh
make -C apps/web serve    # local preview with live reload
make -C apps/web build    # production site in apps/web/public/
mdbook build apps/docs
cargo xtask check-sites   # offline links, anchors, images and installer checks
```

Override `BUN` and `MDBOOK` to use other binary locations. The build copies
the CLI installers to `/install`, `/install.sh` and `/install.ps1`. The
dev server does not include them. Do not maintain separate copies.

The site reads the public GitHub star count at build time, never in a
visitor's browser. If GitHub is unavailable it uses the last verified count
in `src/site.ts`. Set `WRAPPER_GITHUB_STARS` to an integer for an offline
build. Run `cargo xtask brand` when changing the shared web fonts or the
social image, then rebuild both sites before running `check-sites`.

## Layout

- `src/pages/`: the home page, the Markdown pages from `src/content/pages/`,
  `sitemap.xml`, `robots.txt` and the per-page social images under `/og/`.
- `src/site.ts`: URLs and release switches (see the publishing checklist).
- `src/home.ts`, `src/install.ts`: the landing page's copy and install
  methods, shared by the page and `/index.md`.
- `src/markdown.ts`: builds the Markdown twins and `llms.txt`. The docs list
  in `llms.txt` comes from `../docs/src/SUMMARY.md`.
- `static/`: files served as-is. `cargo xtask brand` writes the icons,
  `lockup.svg` and the home page's `og.png` here. See the
  [brand guide](../../packages/brand/BRAND.md). Web fonts are served locally;
  see `static/fonts/WEBFONTS.txt` for the font credits and license.

Each page sets its title, description, canonical URL, Open Graph and Twitter
tags. The home page also carries `WebSite`, `SoftwareApplication` and
`FAQPage` structured data. The canonical host is `https://wrapper.sh`;
`www.wrapper.sh` redirects to it.

## Local download preview

After `cargo xtask checksums`, use `dist/` or set `DIST` to another directory
containing all four archives, four Linux packages and both checksum files.
Relative paths are resolved from `apps/web`.

```sh
make -C apps/web preview
cargo xtask check-sites
python3 -m http.server 4186 --bind 127.0.0.1 --directory apps/web/public
```

This sets `WRAPPER_LOCAL_PREVIEW=1` for the build, links local `/docs/` and
`/downloads/`, and checks the copied files with `shasum`. The preview calls
`cargo xtask link-preview` to keep the guides' links to the website local
and mark the copies `noindex`. Never publish preview output. Run a fresh
`make -C apps/web build` for production.

## Publishing checklist

- Publish a verified single-binary CLI release **before** deploying the
  installers. See [operations](../../OPERATIONS.md). In `src/site.ts` set
  `cliRelease` to its exact `v`-prefixed tag only after checking the
  assets, tap and both installers. Empty is the state before the first
  release: source instructions and a Homebrew row without a copy button
  that says the tap still installs Classic. The installation guide,
  Classic guide and root README no longer describe that state. Never point
  the local-first installer at Classic's assets. Keep `/classic/`, its
  pinned v0.2.4 downloads and the MIT notice intact. The guides recommend
  `heycupola/tap/wrapper@0.2` for Classic, so keep that formula available.
- Keep `testflightPairing` false until the public `testflight` invite
  actually serves a QR-capable viewer (0.2.0+) with updated instructions.
- The viewer is a yearly subscription. `viewerPrice` repeats its US price
  from App Store Connect in the landing page and the FAQ. When the app is on
  sale, set `appStore` to its App Store URL: the copy drops the future tense
  and the card links to the store. Then update the mobile viewer guide, the
  introduction and the root README, which still describe the beta.
- Have the owner review support, privacy, terms, the [source license](../../LICENSE)
  and [logo usage](TOOL-LOGOS.md). Publish the new guides with the site.
- Publish `public/` at the domain root. For Vercel, use `apps/web` as the
  project root and include sources outside that directory so the build can
  read `../cli/scripts/` and `../docs/src/SUMMARY.md` and embed
  `../../LICENSE` on `/license/`.
  `vercel.json` sets the install and build commands and the security
  headers. Add both `wrapper.sh` and `www.wrapper.sh` to the project, with
  `wrapper.sh` as the primary domain, so Vercel redirects `www` to it. Keep
  that redirect a domain setting: a second one in `vercel.json` loops with a
  project whose primary domain is still `www`.
- After the first deploy, submit `https://wrapper.sh/sitemap.xml` in Google
  Search Console and check a page in a social preview debugger.
- For another static host, apply `static/_headers` or equivalent headers.
  All three installer URLs must serve the unmodified scripts as plain text,
  and the `.md` files must be served as `text/markdown`.
