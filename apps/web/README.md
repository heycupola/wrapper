# `web`

The Wrapper website at `wrapper.sh`. It is a Next.js (App Router) project built
as a fully static export: no server code, no accounts, no cookies, no analytics,
and no third-party scripts. It needs no environment variables.

## Routes

| Path                                   | Source                                               |
| -------------------------------------- | ---------------------------------------------------- |
| `/`                                    | `app/page.tsx` → `components/horizontal-landing.tsx` |
| `/privacy-policy`, `/terms-of-service` | `app/privacy-policy`, `app/terms-of-service`         |
| `/support`                             | `app/support`                                        |
| `/install`, `/install.sh`              | copy of `apps/cli/scripts/install.sh` (see below)    |
| `/sitemap.xml`, `/robots.txt`          | `app/sitemap.ts`, `app/robots.ts`                    |
| `/manifest.webmanifest`                | `app/manifest.ts`                                    |
| `/opengraph-image`                     | `app/opengraph-image.tsx` (rendered at build time)   |

## Landing page

Five scenes, in order: `#intro` (hero, install command, interactive demo),
`#connection` (how the phone reaches the computer), `#trust` (who can see and
type), `#open-source` (license and what is free), and `#questions` (FAQ and
footer). Scene copy lives inline in `components/horizontal-landing.tsx`; the FAQ
lives in `lib/faq-content.ts` and is also emitted as FAQ JSON-LD. The hero demo
is a reducer in `components/hero-demo/demo-session.ts`.

At 1024px and above, a `100dvh` sticky viewport maps vertical scroll to
horizontal track movement (`components/horizontal-scroll.tsx`, Lenis for wheel
smoothing). Below 1024px, and whenever reduced motion is requested, the same DOM
becomes a normal vertical page. Install links point at `#intro`; from other pages
they open `/` and remember the target scene for a moment in `sessionStorage`.

Visual tokens, motion rules, and voice guidance live in [`BRAND.md`](BRAND.md).

## Install script

`scripts/install-script.ts` copies `apps/cli/scripts/install.sh` to
`public/install` and `public/install.sh` before `dev` and `build` (both are
git-ignored). The served installer is therefore a snapshot of the commit that
was built, not a live read of `main`.

## Security headers

Response headers live with the host in `vercel.json`: CSP, `X-Frame-Options`,
HSTS, `nosniff`, referrer and permissions policies, plus `text/plain` for the
installer and `image/png` for the extensionless OG image. Next.js inlines small
scripts into each page, so the header CSP allows `'unsafe-inline'` scripts.
After the build, `scripts/csp.ts` adds a per-page
`<meta http-equiv="Content-Security-Policy">` that lists the SHA-256 hash of
every inline script on that page. Browsers enforce both policies, so only those
exact scripts run.

## Local development

```bash
bun install                  # from the repo root
bun run --cwd apps/web dev   # http://localhost:3000
```

## Checks

```bash
bun run --cwd apps/web check-types
bun run --cwd apps/web lint
bun run --cwd apps/web format:check
bun run --cwd apps/web test
```

## Build and deploy

```bash
bun run --cwd apps/web build   # writes the static site to apps/web/out
```

Any static host can serve `out/`. It assumes clean URLs (`/support` serves
`support.html`) and the headers in `vercel.json`; on another host, port those
settings. The GitHub star count in the header is fetched once at build time.
