# Wrapper brand

This file is the source of truth for how Wrapper looks. The website, the docs,
the CLI and the mobile app all take their logo, colours and type from this
package. If a surface disagrees with this file, the surface is wrong.

Wrapper is a terminal you own: it runs on your machine, it is free and open
source, and nothing about it depends on a service we run. The brand should feel
like a warm phosphor terminal: dark, quiet, one amber light that means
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

- One flat colour. No gradients, shadows, glows, outlines, bevels or 3D.
- Square corners. Never round the mark itself.
- Never rotate, mirror, stretch, or redraw it with different proportions.
- Clear space on every side is 4 units (the corner's thickness).
- Minimum size is 12px. Below 32px, render at a whole multiple of 8px so every
  edge lands on a pixel.

Allowed colourings:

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
- The mark is centred vertically on the middle of the x-height.

Write "Wrapper" in prose and `wrapper` for the command.

## Icons

App icon and favicon tiles are a flat rounded square with the mark centred.

- Tile: canvas `#0F0D0A`, mark ink `#F3EDE0`. This is the default everywhere.
- Light tile (`#F6F1E7`, mark `#1A1610`) only where a dark tile is not allowed.
- Corner radius is 21.875% of the tile side for tiles we round ourselves. Do
  not round or add alpha to the iOS app icon; the system masks it.
- Mark side is the largest multiple of 8px that is at most 60% of the tile
  side (16 → 8, 32 → 16, 48 → 24, 180 → 104, 192 → 112, 512 → 304,
  1024 → 608).
- The SVG favicon is the bare mark filling the 16-unit grid, ink that follows
  `prefers-color-scheme`.

## Colour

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

Dark is the primary theme: it is what the social image, the app icon and the
first paint of the site use. Light must still be complete and correct.

How to use amber:

- Amber means live: the cursor, the one primary action in a view, a connected
  session, focus rings, the active item.
- Never use amber as a background wash, a decorative stripe or a second-level
  heading colour. One amber thing per view is the target.
- Amber fills carry `#1A1204` text. On the light canvas, amber-coloured text
  uses `#8A5A00`; `#F2A516` is for fills only.
- There is no separate warning hue. A warning is ink text with a plain label.
- Terminals keep their own ANSI colours. Those are not part of the palette.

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
- Prefer a 1px border in the border colour over a shadow.
- No gradients, glows, blurs or noise textures on any surface.

## Voice

Short, literal sentences. Say the mechanism instead of the adjective.

- "Your terminal, on your phone."
- "Open source. No account. Runs on your machine."
- "Scan a code to pair. Nothing else to set up."
- "Nothing leaves your machine until you share a session."

Do not say or imply: accounts, sign-in, plans, pricing, Pro, a Wrapper cloud,
or any server we operate. Do not use "revolutionary", "effortless",
"military-grade" or similar.

## Social image

1200 × 630, dark canvas. Lockup top left, one headline in Geist SemiBold, one
supporting line in muted ink, and at most one amber element. The default
headline is "Your terminal, on your phone." with the supporting line
"Open source. No account. Runs on your machine."

## Regenerating assets

Run `cargo xtask brand` from the workspace root. The Rust generator in
`tools/xtask/src/brand.rs` outlines the wordmark, rasterizes the icons and
social cards, and updates the website, documentation and this directory.
It reads the bundled Geist fonts and their OFL license from
`apps/web/static/fonts/` and the adaptive favicon from `apps/docs/theme/`.
It does not fetch fonts or depend on fonts installed on your computer.

Maintainers with a separate private viewer checkout can use
`cargo xtask brand /path/to/viewer` to also refresh its app icon, light and
dark marks and fonts. Review changes in the two repositories separately.
Build both sites and run `cargo xtask check-sites` after regenerating.
