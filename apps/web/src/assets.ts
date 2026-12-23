import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

// Astro builds from apps/web, as in `pages/og/[page].png.ts`.
const dir = join(process.cwd(), "static");
const hash = createHash("sha256");
for (const name of readdirSync(dir).filter((file) => /\.(css|js)$/.test(file)).sort()) {
  hash.update(name).update(readFileSync(join(dir, name)));
}
const version = hash.digest("hex").slice(0, 10);

/**
 * The address of a stylesheet or script in `static/`. Browsers keep these files
 * for hours, so without the version a new page could load with old styles.
 */
export const versioned = (path: `/${string}.${"css" | "js"}`) => `${path}?v=${version}`;
