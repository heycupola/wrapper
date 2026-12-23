import { satteri } from "@astrojs/markdown-satteri";
import { defineConfig } from "astro/config";

export default defineConfig({
  site: "https://wrapper.sh",
  // `static/` holds the brand assets `cargo xtask brand` writes, and
  // `cargo xtask check-sites` reads the build from `public/`.
  publicDir: "./static",
  outDir: "./public",
  // The CSP allows no inline scripts or styles.
  build: { format: "directory", inlineStylesheets: "never" },
  devToolbar: { enabled: false },
  // Compression drops the whitespace between inline elements that the demo's text relies on.
  compressHTML: false,
  markdown: {
    // Highlighting sets inline styles, which the CSP blocks.
    syntaxHighlight: false,
    // `## Heading {#id}` keeps existing deep links such as /support/#security.
    processor: satteri({ features: { attributes: true, smartPunctuation: false } }),
  },
});
