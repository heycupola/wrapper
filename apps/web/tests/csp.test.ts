import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { describe, test } from "node:test";
import { inlineScriptHashes, pagePolicy, withPagePolicy } from "../scripts/csp";

const sha = (body: string) =>
  `'sha256-${createHash("sha256").update(body, "utf8").digest("base64")}'`;

const PAGE = [
  '<!DOCTYPE html><html><head><meta charSet="utf-8"/>',
  '<script src="/_next/static/chunks/main.js" async=""></script>',
  "</head><body>",
  '<script>self.__next_f.push([1,"é"])</script>',
  '<script type="application/ld+json">{"@type":"FAQPage"}</script>',
  '<script>self.__next_f.push([1,"é"])</script>',
  '<script type="module">import("/x.js")</script>',
  "</body></html>",
].join("");

describe("static page CSP", () => {
  test("hashes executable inline scripts once and skips external and data blocks", () => {
    assert.deepEqual(inlineScriptHashes(PAGE), [
      sha('self.__next_f.push([1,"é"])'),
      sha('import("/x.js")'),
    ]);
  });

  test("allows no inline script without a hash and no third-party origin", () => {
    const policy = pagePolicy(PAGE);
    const scriptSrc = policy.split("; ").find((directive) => directive.startsWith("script-src"));
    assert.match(scriptSrc ?? "", /^script-src 'self' 'sha256-/);
    assert.doesNotMatch(scriptSrc ?? "", /unsafe/);
    assert.doesNotMatch(policy, /https?:/);
  });

  test("lands right after the charset, before any script, and only once", () => {
    const html = withPagePolicy(PAGE);
    assert.ok(
      html.startsWith(
        '<!DOCTYPE html><html><head><meta charSet="utf-8"/><meta http-equiv="Content-Security-Policy"',
      ),
    );
    assert.equal(withPagePolicy(html), html);
  });
});
