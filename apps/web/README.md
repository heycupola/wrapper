# wrapper.sh

Static site built with [Astro](https://astro.build/). Every page is
prerendered HTML. Native controls and CSS handle the install options and
FAQ. The install section starts with a prompt for a coding agent, which
points to `/agent.md`. The Terminal tab has the commands and downloads, and
`static/os.js` selects this computer there.
`static/demo.js` handles copying and runs the shortcut exercise. The FAQ
and its structured data share one source, `src/questions.ts`.
There is no live shell or external script.

The home page ships in 20 languages. `/` is US English. Other languages
live at `/<language>/`. On the first visit the site follows the browser
language, which follows the operating system. An unknown language stays
on US English. Choosing a language in the footer stores `wrapper_lang`.
The CLI and the docs stay in US English.

The landing page plays three simulated sessions once: approving an edit in
Claude Code, replying to Codex and following a deployment. `static/player.js`
keeps the computer and phone in sync and pauses offscreen. With reduced motion
enabled, use the playback control to switch between the prompt and the outcome.
Without JavaScript, the first prompt and installation options remain visible.

Choose a computer under Terminal at `/#install` to change the preview,
keyboard and install methods. The iOS viewer and its price are right under
the hero, at `/#viewer`.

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
- `src/markdown.ts`: builds the Markdown twins, `llms.txt` and `/agent.md`,
  the steps a coding agent follows to install the CLI. The docs list
  in `llms.txt` comes from `../docs/src/SUMMARY.md`.
- `static/`: files served as-is. `cargo xtask brand` writes the icons,
  `lockup.svg` and the home page's `og.png` here. See the
  [brand guide](../../packages/brand/BRAND.md). Web fonts are served locally;
  see `static/fonts/WEBFONTS.txt` for the font credits and license.

Each page sets its title, description, canonical URL, Open Graph and Twitter
tags. The home page's title and description are `headline` and `description`
in the copy, in every language. The home page also carries `WebSite`,
`SoftwareApplication` and `FAQPage` structured data. A page in
`src/content/pages/` with `guide: true` carries `TechArticle` data and is
listed in `/llms.txt` under Guides. Add its link to `guides.md` too. The
facts about other products in `compare.md` have a date: check them against
the linked sources when you change it. `cargo xtask check-sites` fails when
an indexable page has no canonical URL, title or description of its own, or
is missing from its sitemap. The canonical host is `https://wrapper.sh`;
`www.wrapper.sh` redirects to it.

## Mailing list

The home page has a sign-up form. Its three functions in `api/` run on Vercel,
the words of the emails are in [`packages/email`](../../packages/email), and
[Resend](https://resend.com) sends them and holds the list. There is no
database: an address waits for its confirmation inside the link it was sent.

| Email | Sent when |
| --- | --- |
| Confirm your address | Someone signs up. At most one a day for each address. |
| Welcome | They open the link, which works for 48 hours. Needs a postal address. |
| Wrapper x.y.z | A production build has a new `cliRelease`. The changes come from `CHANGELOG.md`. Needs a postal address. |
| The app is out | A production build has an `appStore` URL. Needs a postal address. |
| Goodbye | They unsubscribe from the confirmation page or the welcome email. |

`scripts/announce.ts` sends the two news emails after a production build, one
hour later, to everyone on the list. Cancel one under Broadcasts in Resend
within that hour. Each has a name there and never goes out twice, so leave
sent broadcasts and drafts in place. To add an opening line to a release
email, put a paragraph under the version's heading in `CHANGELOG.md`.

- `src/list/config.ts` has the sender, the segment and the postal address.
  US law asks for that address in marketing email, so without one only the
  confirmation and the goodbye go out. The first production build with one
  announces the current release, and the app if it is out, to everyone on the
  list. To hold one back, first make a draft with its name in Resend.
- `RESEND_API_KEY` in Vercel needs full access, because it manages contacts and
  broadcasts. The links in emails are encrypted with it. After you replace it,
  unsubscribe links in earlier welcome emails stop working and their page points
  to support@wrapper.sh.
- A rate limit rule for `/api/subscribe` in Vercel's firewall keeps one visitor
  from using up the account's daily emails.
- `bun test` checks the functions against a stand-in for Resend.

## Notification relay

`api/push.ts` passes a sealed notification from someone's computer to Apple or
Google, as [GATEWAY.md section 4.5](../../packages/protocol/GATEWAY.md)
describes. It keeps nothing: no database, no log of tokens or sealed text. It
can't read the text, because only the phone has the key.

| Variable in Vercel | Value |
| --- | --- |
| `APNS_KEY` | The contents of the `.p8` key from the Apple Developer account, with Apple Push Notifications service enabled |
| `APNS_KEY_ID` | That key's 10-character ID |
| `APNS_TEAM_ID` | The team ID |
| `APNS_TOPIC` | The app's bundle ID. Default: `sh.wrapper.mobile` |
| `FCM_SERVICE_ACCOUNT` | The JSON of a Firebase service account that may send messages. Only for the Android app |

- Without Apple's three values the relay answers `503` for an iPhone, and
  without the service account for an Android phone. Computers drop the
  notification and go on.
- Add a rate limit rule for `/api/push` in Vercel's firewall, as for
  `/api/subscribe`. A computer sends at most six a minute for each phone.
- Replacing the Apple key needs no change on phones or computers.
- `bun test` checks the function against stand-ins for both services.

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
  installers. See [operations](../../OPERATIONS.md). In `src/site.ts`, set
  `cliRelease` to the exact `v`-prefixed tag only after the assets, tap,
  and both installers match. The current tag is `v0.5.0`. Leave it empty
  only for a rehearsal that must not offer release downloads. Never point
  these installers at a v0.2 release. Keep `/classic/` and its pinned
  v0.2.4 downloads for people who still have that binary. The current
  formula is `heycupola/tap/wrapper`; Classic stays at
  `heycupola/tap/wrapper@0.2`.
- The viewer is a yearly subscription. `viewerPrice` is its US price from
  App Store Connect, and `appStore` is its App Store URL.
  `src/i18n/viewer.ts` has the words around them in every language. When the
  price changes, update the mobile guide, introduction and root README by
  hand.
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
