# Tool logos

`src/components/Transcript.astro` names the tools in the terminal examples
and captions. These examples are not integrations or a list of supported tools.
The following provenance covers the earlier `ToolLogo.astro` selector and
retained assets. It does not grant permission to reuse them in marketing.
Sources checked 2026-12-18.

| `name` | Mark | Source | License / terms |
| --- | --- | --- | --- |
| `git` | Git icon, `#f03c2e` | [git-scm.com/community/logos](https://git-scm.com/community/logos), `Git-Icon-1788C.svg` ([git/git-scm.com@aedda2e](https://github.com/git/git-scm.com/blob/aedda2e0fde56cd06f07d1c5b1cf8f3b4f49a4ae/static/images/logos/downloads/Git-Icon-1788C.svg)) | "Git Logo by Jason Long", [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/); [Git trademark policy](https://git-scm.com/about/trademark) |
| `claude` | Claude Spark, Clay `#d97757`. This is the symbol in the official Claude Code logo. | [Anthropic press kit](https://www.anthropic.com/press-kit), `Claude logos/3 Claude Spark/SVG/Claude Spark - Clay.svg` | Anthropic trademark. [Trademark guidelines](https://www.anthropic.com/legal/trademark-guidelines): no color/proportion changes, prior approval for use |
| `codex` | OpenAI Blossom, monochrome. This is the symbol in the official Codex logo. | [openai.com/brand](https://openai.com/brand/), `OpenAI-logos.zip` → `SVGs/OAI_OpenAI-Blossom_Black.svg` | OpenAI trademark. [Brand guidelines and usage terms](https://openai.com/brand/#usage-terms): black or white only, no alteration |
| `test` | Cargo, stacked crates | [Cargo-Logo-Small.png](https://github.com/rust-lang/cargo/blob/1861bcf4b3c6984593cb1405398abe7bb6b96efa/doc/book/src/images/Cargo-Logo-Small.png) | [MIT](static/cargo-license.txt); [Rust trademark policy](https://rustfoundation.org/policy/rust-trademark-policy/) |

## Changes from the source files

- Git, Claude and Codex retain the original `d` data. Codex uses the full
  `viewBox="0 0 716 716"` with black or white fill according to system appearance.
- Cargo: crop transparent margins, resize to 72 × 72 and encode lossless
  WebP. Source Git blob: `e3a99208c287bc3fba67de085255df1b4ad22c0a`.
- `src/components/OsIcon.astro` uses the Apple, Android and Linux paths from
  [Simple Icons](https://github.com/simple-icons/simple-icons/tree/f2d2ed1f1615f6a07958b923cad9454c6961e352/icons)
  and the four-square Windows symbol. These are platform labels, not badges.

## Why these marks

- Codex: OpenAI's brand page says "The primary logos for ChatGPT and Codex combine the OpenAI Blossom with each
  product's wordmark" (`Codex-logos.zip` → `OAI_Codex_Lockup_*.svg`). The current Codex app
  (`com.openai.codex` 26.1215.22330) and the VS Code extension also use the Blossom as their icon. The cloud
  with a `>_` prompt from early 2026 is retired. Third-party icon sets still ship it, so don't use it.
- `cargo test` is a Cargo command. The Rust language logo is not the Cargo logo.

## Obligations

- Keep the [public credits](src/content/pages/support.md) and Cargo notice with the site.
- Anthropic: written approval is needed before using the Spark (marketing@anthropic.com). Without approval,
  drop the icon and keep the text label.
- OpenAI: use only black or white and retain the original view box.
- None of the marks may suggest endorsement. Keep them out of Wrapper's own branding.
