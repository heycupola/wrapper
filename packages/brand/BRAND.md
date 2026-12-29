# Wrapper brand

This file is the source of truth for how Wrapper looks. The website, the docs,
the CLI, and the iOS viewer all take their logo, colors, and type from this
package. If a surface disagrees with this file, the surface is wrong.

The local-first CLI runs on your machine and does not depend on a service
we run. It is [source-available](../../LICENSE), free for personal use and
unmodified internal use. The iOS viewer is a separate app. The brand should
feel like a warm phosphor terminal: dark, quiet, one amber light that means
"this is live".

## The mark

The mark is a corner wrapping a block. The block is the terminal cursor; the
corner is the wrapper around it.

It is drawn on a 16-unit square grid and has exactly two shapes:

- Corner: `M0 0H16V4H4V16H0Z` (an L, 4 units thick)
- Block: `M6 6H16V16H6Z` (a 10-unit square)

The gap between them is 2 units. The ratio 4 : 2 : 10 never changes.

```svg
<svg viewBox="0 0 16 16"><path d="M0 0H16V4H4V16H0ZM6 6H16V16H6Z"/></svg>
```

Rules:

- One flat color. No gradients, shadows, glows, outlines, bevels, or 3D.
- Square corners. Never round the mark itself.
- Never rotate, mirror, stretch, or redraw it with different proportions.
- Clear space on every side is 4 units (the corner's thickness).
- Minimum size is 12px. Below 32px, render at a whole multiple of 8px so every
  edge lands on a pixel.

Allowed colors:

| Surface       | Mark                           |
| ------------- | ------------------------------ |
| Dark canvas   | Ink `#F3EDE0`                  |
| Light canvas  | Ink `#1A1610`                  |
| Amber surface | Text-on-accent `#1A1204`       |

One variant is allowed, on the dark canvas only: the **cursor variant**, where
the corner is ink and the block is accent amber. Use it where the product is
live or waiting (a loading state, a connected session, the CLI banner). The
block may blink like a cursor (`steps(1)`, about 1.1s per cycle, off when
`prefers-reduced-motion` is set). Nothing else about the mark ever moves.

### In the terminal

The CLI draws the mark with half-block characters, 8 columns by 4 rows:

```
████████
██ ▄▄▄▄▄
██ █████
██ █████
```

In the cursor variant the corner (`██` columns and the top row) is the default
foreground and the block (`▄▄▄▄▄`, `█████`) is amber. Respect `NO_COLOR`.

## Wordmark and lockup

The wordmark is `wrapper`, lowercase, set in Geist Mono SemiBold with default
spacing. It ships as outlined paths, not live text.

In the lockup the mark sits to the left of the wordmark:

- Mark side: 0.93 of the font size.
- Gap between mark and wordmark: 0.85 of the mark side.
- The mark is centered vertically on the middle of the x-height.

Write "Wrapper" in prose and `wrapper` for the command.

## Icons

App icon and favicon tiles are flat, rounded squares with the mark centered.

- Tile: canvas `#0F0D0A`, mark ink `#F3EDE0`. This is the default everywhere.
- Light tile (`#F6F1E7`, mark `#1A1610`) only where a dark tile is not allowed.
- Corner radius is 21.875% of the tile side for tiles we round ourselves. Do
  not round or add alpha to the iOS app icon; the system masks it.
- Mark side is the largest multiple of 8px that is at most 60% of the tile
  side (16 → 8, 32 → 16, 48 → 24, 180 → 104, 192 → 112, 512 → 304,
  1024 → 608).
- The SVG favicon is the bare mark filling the 16-unit grid, ink that follows
  `prefers-color-scheme`.

## Color

The palette is called Amber phosphor. Everything is a flat fill.

| Role            | Dark      | Light     |
| --------------- | --------- | --------- |
| Canvas          | `#0F0D0A` | `#F6F1E7` |
| Surface         | `#17140F` | `#FFFDF8` |
| Surface, muted  | `#1F1B15` | `#EDE6D8` |
| Border          | `#2E2820` | `#DDD4C2` |
| Ink             | `#F3EDE0` | `#1A1610` |
| Ink, muted      | `#A39A88` | `#6B6353` |
| Accent          | `#FFB224` | `#F2A516` |
| Text on accent  | `#1A1204` | `#1A1204` |
| Accent as text  | `#FFB224` | `#8A5A00` |
| Success         | `#7BC98F` | `#2F7D4F` |
| Danger          | `#F0705A` | `#B93A2B` |
| Terminal canvas | `#0B0907` | `#0B0907` |
| Terminal text   | `#F3EDE0` | `#F3EDE0` |

Dark is the primary theme for the social image and the app icon. The website
and docs follow the system appearance from the first paint.

How to use amber:

- Amber means live: the cursor, the one primary action in a view, a connected
  session, focus rings, the active item.
- Never use amber as a background wash, a decorative stripe or a second-level
  heading color. One amber thing per view is the target.
- Amber fills carry `#1A1204` text. On the light canvas, amber text
  uses `#8A5A00`; `#F2A516` is for fills only.
- There is no separate warning hue. A warning is ink text with a plain label.
- Terminals keep their own ANSI colors. Those are not part of the palette.

## Type

- Mono: Geist Mono (Regular 400, SemiBold 600). The wordmark, commands, code,
  small labels, anything the user would type or read in a terminal.
- Sans: Geist (Regular 400, SemiBold 600). Headings and body copy.
- Headings are SemiBold with tight leading (about 1.05 to 1.15) and slightly
  negative tracking. Body is Regular at 16 to 18px with 1.55 leading.
- Sentence case everywhere. No all-caps headings.

Both families are licensed under the SIL Open Font License and are bundled;
nothing is loaded from a font CDN.

## Shape

- Base spacing unit 4px; scale 4, 8, 12, 16, 24, 32, 48, 64, 96, 128.
- Radius 6, 10, 16, 24px. The brand is squarer than a typical SaaS site:
  prefer the small radii, and use full pills only for status chips.
- Prefer a 1px border in the border color over a shadow.
- No gradients, glows, blurs or noise textures on any surface.

## Website and docs

Use a white or charcoal (`#101010`) canvas, Cal Sans headings and Manrope
body text. Keep commands in Geist Mono. All three fonts are served locally.
Use the same amber for the primary action, selected platform, active guide
and highlighted keys. Use `#8A5000` for amber text on white. There is no
appearance switch. The footer credit is “© 2026 Wrapper by Cupola” in one
muted color.

The devices can use shading, shadows, and color inside the display.
Show a real task, not a row of vendor logos. Start with a coding agent and
make it clear that any terminal command works. Match the visitor's platform
where possible; Windows runs the CLI in WSL 2.

Shelly is the [hermit crab](../../apps/web/static/shelly.svg), drawn without a
terminal on her back. The amber, ink and cream drawing belongs in empty
states and help sections. Keep it separate from the mark and wordmark.

## Email

Emails follow the website's canvas and type, with commands on the terminal
canvas. The one button is ink, as in the app: Gmail's dark mode recolors the
page, and it turns amber brown. `packages/email/src/layout.ts` is the only
layout. The logo is the dark icon tile, because some inboxes recolor the page
but not its images.

## Viewer app

The iOS viewer follows the website, not the dark phosphor palette:
a white or charcoal (`#101010`) canvas with neutral greys, Cal Sans for screen
titles, the system typeface for everything else, and Geist Mono for commands,
codes and the terminal. It is built from the platform's own components
(SwiftUI system controls).

The app is monochrome. The primary action is ink (`#1B1B1B` on light,
`#F5F5F4` on dark) with the opposite color as its label. Amber appears only in
the terminal cursor and the prompt glyph on a session, never on buttons, tiles,
keys, links or tints. Shelly belongs on the welcome screen and in empty states.

## Voice

Write the CLI and the docs in US English (`en-US`). The website and the iOS
viewer use that same source copy, and they also ship it in the languages
listed on the site. If a visitor's language is not in that set, show US English.
Keep commands, protocol values, and user-provided text intact.
Write short, literal sentences. Say the mechanism instead of the adjective.
Name a coding agent when it makes the mechanism clear, then say that any
terminal command works. Do not repeat the same agent sentence on every surface.

- "Your AI agents, from any device."
- "Run them on a VPS. Rejoin from a laptop or phone."
- "Share any terminal. No Wrapper account."
- "A coding agent needs no plugin. If it runs in the terminal, a paired device can follow it."
- "Scan the QR code and check that the codes match."
- "Nothing leaves your machine until you share a session."

Do not imply the local-first CLI has accounts, sign-in, paid plans, Pro, a
Wrapper cloud or any server we operate. Call the older account-based version
“Wrapper Classic” and mark it deprecated. Describe store purchases separately
from the CLI.
Do not use "revolutionary", "effortless",
"military-grade" or similar.

## Social image

1200 × 630, dark canvas. Lockup top left, one headline in Geist SemiBold, one
supporting line in muted ink, and at most one amber element. The default
headline is "Your AI agents, from any device." with the supporting line
"Run them on a VPS. Rejoin from a laptop or phone."

## Regenerating assets

Run `cargo xtask brand` from the workspace root. The Rust generator in
`tools/xtask/src/brand.rs` outlines the wordmark, rasterizes the icons and
social cards, and updates the website, documentation and this directory.
It reads the bundled Geist fonts and copies the docs' web fonts and license
notices from `apps/web/static/fonts/`. The adaptive favicon comes from
`apps/docs/theme/`.
It does not fetch fonts or depend on fonts installed on your computer.

Maintainers with a separate private viewer checkout can use
`cargo xtask brand /path/to/viewer` to also refresh its app icon, light and
dark marks and fonts. Review changes in the two repositories separately.
Build both sites and run `cargo xtask check-sites` after regenerating.
