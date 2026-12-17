import { createHash } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

/**
 * Per-page Content-Security-Policy for the static export.
 *
 * Next.js inlines its hydration payload as `<script>` tags in every page, so a
 * header-only policy has to allow `'unsafe-inline'` scripts. This pass hashes
 * each page's inline scripts and writes a `<meta>` policy that allows exactly
 * those. Browsers enforce every policy they receive, so the host's header
 * (`vercel.json`) and this tag together allow only the hashed inline scripts.
 *
 * `frame-ancestors` is not honoured in a `<meta>` policy; it stays in the
 * header.
 */

const OUT_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "..", "out");

const SCRIPT_TAG = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
const NON_JS_TYPE = /\btype\s*=\s*["']?(?!text\/javascript|module)[^"'\s>]+/i;

/** Hashes of the inline scripts the browser will execute, in document order. */
export function inlineScriptHashes(html: string): string[] {
  const hashes = new Set<string>();
  for (const [, attributes = "", body = ""] of html.matchAll(SCRIPT_TAG)) {
    if (/\bsrc\s*=/i.test(attributes) || NON_JS_TYPE.test(attributes) || body === "") continue;
    hashes.add(`'sha256-${createHash("sha256").update(body, "utf8").digest("base64")}'`);
  }
  return [...hashes];
}

export function pagePolicy(html: string): string {
  return [
    "default-src 'self'",
    ["script-src 'self'", ...inlineScriptHashes(html)].join(" "),
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data:",
    "font-src 'self'",
    "connect-src 'self'",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'none'",
  ].join("; ");
}

/** Inserts the policy right after the charset declaration, ahead of every script. */
export function withPagePolicy(html: string): string {
  if (html.includes('http-equiv="Content-Security-Policy"')) return html;
  const tag = `<meta http-equiv="Content-Security-Policy" content="${pagePolicy(html)}"/>`;
  const charset = /<meta charSet="utf-8"\/>/i.exec(html);
  if (charset) {
    const at = charset.index + charset[0].length;
    return html.slice(0, at) + tag + html.slice(at);
  }
  return html.replace(/<head>/i, `<head>${tag}`);
}

function htmlFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return htmlFiles(path);
    return entry.name.endsWith(".html") ? [path] : [];
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const files = htmlFiles(OUT_DIR);
  for (const file of files) {
    writeFileSync(file, withPagePolicy(readFileSync(file, "utf8")));
  }
  console.log(`content security policy -> ${files.length} pages`);
}
