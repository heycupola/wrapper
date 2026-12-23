import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

/**
 * URL of a stylesheet or script in `static/`, versioned by its content.
 * Browsers keep these files for hours, so without it a returning visitor
 * gets a new page with the previous release's styles.
 */
export function asset(path: `/${string}`) {
  const hash = createHash("sha256").update(readFileSync(`static${path}`)).digest("hex").slice(0, 10);
  return `${path}?v=${hash}`;
}
