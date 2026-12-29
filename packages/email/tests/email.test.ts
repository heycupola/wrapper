import { describe, expect, test } from "bun:test";
import { confirmAddress, release, resendUnsubscribeUrl } from "../src/index.js";
import { samples } from "../src/samples.js";

describe.each(Object.entries(samples))("%s", (_name, email) => {
  test("carries every link in both parts", () => {
    const links = [...email.html.matchAll(/href="([^"]+)"/g)].map((match) => match[1]!.replaceAll("&amp;", "&"));
    for (const link of links.filter((link) => link !== "https://wrapper.sh")) expect(email.text).toContain(link);
  });

  test("leaves no markup or missing value behind", () => {
    expect(email.text).not.toMatch(/[`<>]|\*\*|undefined/);
    expect(email.html).not.toMatch(/`|\*\*|undefined/);
  });

  // Gmail cuts a message off at 102 KB.
  test("stays under Gmail's size limit", () => {
    expect(Buffer.byteLength(email.html)).toBeLessThan(102_000);
  });
});

const list = { unsubscribeUrl: "https://example.com/u?a=1&b=2", postalAddress: "1 Main St" };

test("escapes values", () => {
  const { html } = release({ version: "1", summary: "<img src=x>", changes: ['"a" & b'], url: "https://example.com", list });
  expect(html).not.toContain("<img src=x>");
  expect(html).toContain("&quot;a&quot; &amp; b");
  expect(html).toContain("https://example.com/u?a=1&amp;b=2");
});

test("leaves Resend's unsubscribe placeholder as it is", () => {
  const { html, text } = release({ version: "1", summary: "", changes: [], url: "https://example.com", list: { ...list, unsubscribeUrl: resendUnsubscribeUrl } });
  expect(html).toContain('href="{{{RESEND_UNSUBSCRIBE_URL}}}"');
  expect(text).toContain("Unsubscribe: {{{RESEND_UNSUBSCRIBE_URL}}}");
});

test("refuses a link that is not https", () => {
  expect(() => confirmAddress({ confirmUrl: "javascript:alert(1)" })).toThrow();
});

test("mail people signed up for has an address and an unsubscribe link", () => {
  for (const email of [samples.welcome, samples["app-available"], samples.release]) {
    expect(email.text).toContain("Unsubscribe: https://");
    expect(email.text).toContain("Cupola Labs, LLC");
  }
});
