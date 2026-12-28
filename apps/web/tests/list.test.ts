import { afterEach, beforeEach, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { POST as confirm } from "../api/confirm";
import { POST as subscribe } from "../api/subscribe";
import { POST as unsubscribe } from "../api/unsubscribe";
import { news } from "../src/i18n/news";
import { announce, announcements, changes } from "../src/list/announce";
import { list } from "../src/list/config";
import { normalize } from "../src/list/members";
import { confirmExpiry, open, seal } from "../src/list/token";

type Call = { method: string; path: string; body: any; key: string | null };
let calls: Call[];
let contacts: Map<string, { unsubscribed: boolean }>;
let broadcasts: { id: string; name: string }[];
let down: boolean;
const realFetch = globalThis.fetch;
const realAddress = list.postalAddress;

/** The parts of Resend that the list uses. */
beforeEach(() => {
  process.env.RESEND_API_KEY = "re_test";
  list.postalAddress = "1 Main St";
  calls = [];
  contacts = new Map();
  broadcasts = [];
  down = false;
  globalThis.fetch = (async (input: string, init: RequestInit) => {
    const path = decodeURIComponent(input.replace("https://api.resend.com", ""));
    const body = init.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ method: init.method!, path, body, key: new Headers(init.headers).get("Idempotency-Key") });
    if (down) return Response.json({ name: "internal_server_error" }, { status: 500 });
    if (path.startsWith("/broadcasts")) {
      if (init.method === "POST") broadcasts.push({ id: body.name, name: body.name });
      return Response.json({ data: broadcasts, has_more: false });
    }
    if (path.startsWith("/segments")) return Response.json({ data: [...contacts.values()] });
    if (path === "/contacts") contacts.set(body.email, { unsubscribed: body.unsubscribed });
    const email = path.split("/")[1] === "contacts" ? path.split("/")[2] : undefined;
    if (email) {
      if (!contacts.has(email)) return Response.json({}, { status: 404 });
      if (init.method === "GET") return Response.json(contacts.get(email));
      if (init.method === "PATCH") contacts.set(email, { unsubscribed: body.unsubscribed });
      if (init.method === "DELETE") contacts.delete(email);
    }
    return Response.json({ id: "1" });
  }) as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
  list.postalAddress = realAddress;
});

const post = (body: unknown, headers: Record<string, string> = {}) =>
  new Request("https://wrapper.sh/api/x", {
    method: "POST",
    headers: { "Content-Type": "application/json", "Sec-Fetch-Site": "same-origin", ...headers },
    body: JSON.stringify(body),
  });
const emails = () => calls.filter((call) => call.path === "/emails");

test("signing up stores nothing and sends one confirmation a day", async () => {
  expect((await subscribe(post({ email: " Ada@Example.com " }))).status).toBe(204);
  expect((await subscribe(post({ email: "ada@example.com" }))).status).toBe(204);
  expect(contacts.size).toBe(0);
  const [first, second] = emails();
  expect(first.body.to).toBe("ada@example.com");
  // Resend drops a repeat only when both the key and the email are the same.
  expect(second).toEqual(first);
  expect(first.body.html).not.toContain("ada@example.com");
});

test("refuses bots, other sites and things that are not addresses", async () => {
  expect((await subscribe(post({ email: "a@b.co", website: "x" }))).status).toBe(204);
  expect((await subscribe(post({ email: "a@b.co" }, { "Sec-Fetch-Site": "cross-site" }))).status).toBe(403);
  expect((await subscribe(post({ email: "a@b.co" }, { "Content-Type": "text/plain" }))).status).toBe(415);
  for (const email of ["", "a", "a@b", "a@b.co, c@d.co", "<a@b.co>", 1, null]) {
    expect((await subscribe(post({ email }))).status).toBe(400);
  }
  expect(calls).toEqual([]);
  expect(normalize("first.last+tag@mail.example.co.uk")).toBe("first.last+tag@mail.example.co.uk");
});

test("without a postal address, only the confirmation and the goodbye go out", async () => {
  list.postalAddress = "";
  expect((await subscribe(post({ email: "a@b.co" }))).status).toBe(204);
  const joined = await confirm(post({ token: seal("confirm", "a@b.co", confirmExpiry()) }));
  expect(contacts.has("a@b.co")).toBe(true);
  expect((await unsubscribe(post({ token: (await joined.json()).leave }))).status).toBe(204);
  expect(contacts.size).toBe(0);
  expect(emails().map((call) => call.body.subject)).toEqual(["Confirm your email address", "You're unsubscribed from Wrapper"]);
});

test("is closed without a key", async () => {
  delete process.env.RESEND_API_KEY;
  expect((await subscribe(post({ email: "a@b.co" }))).status).toBe(503);
});

test("confirming adds the address and welcomes it once", async () => {
  const token = seal("confirm", "ada@example.com", confirmExpiry());
  const leave = seal("unsubscribe", "ada@example.com");
  expect(await (await confirm(post({ token }))).json()).toEqual({ leave });
  expect(await (await confirm(post({ token }))).json()).toEqual({ leave });
  expect(contacts.get("ada@example.com")).toEqual({ unsubscribed: false });
  expect(emails().map((call) => call.body.subject)).toEqual(["Welcome to Wrapper"]);
  expect(emails()[0].body.headers["List-Unsubscribe-Post"]).toBe("List-Unsubscribe=One-Click");
});

test("someone who left through a broadcast can come back", async () => {
  contacts.set("ada@example.com", { unsubscribed: true });
  await confirm(post({ token: seal("confirm", "ada@example.com", confirmExpiry()) }));
  expect(contacts.get("ada@example.com")).toEqual({ unsubscribed: false });
  expect(emails()).toHaveLength(1);
});

test("unsubscribing deletes the address and says goodbye once", async () => {
  contacts.set("ada@example.com", { unsubscribed: false });
  const token = seal("unsubscribe", "ada@example.com");
  // What Gmail and Apple Mail send.
  const oneClick = () => new Request(`https://wrapper.sh/api/unsubscribe?token=${token}`, { method: "POST", body: "List-Unsubscribe=One-Click" });
  expect((await unsubscribe(oneClick())).status).toBe(204);
  expect((await unsubscribe(post({ token }))).status).toBe(204);
  expect(contacts.size).toBe(0);
  expect(emails().map((call) => call.body.subject)).toEqual(["You're unsubscribed from Wrapper"]);
});

test("a token works for one purpose, until it expires", async () => {
  const now = Date.UTC(2026, 11, 28, 23, 59);
  const token = seal("confirm", "a@b.co", confirmExpiry(now));
  expect(open("confirm", token, now + 48 * 3_600_000)).toBe("a@b.co");
  expect(open("confirm", token, now + 72 * 3_600_000)).toBeUndefined();
  expect(open("unsubscribe", token, now)).toBeUndefined();
  expect(open("confirm", `${token.slice(0, -2)}AA`, now)).toBeUndefined();
  for (const junk of [undefined, "", "x", 1, "A".repeat(2000)]) expect(open("confirm", junk, now)).toBeUndefined();
  expect((await confirm(post({ token: "x" }))).status).toBe(410);
});

test("a failure at Resend is an error, without the address in the log", async () => {
  down = true;
  const logged: string[] = [];
  const realError = console.error;
  console.error = (line: string) => logged.push(line);
  expect((await confirm(post({ token: seal("confirm", "ada@example.com", confirmExpiry()) }))).status).toBe(502);
  console.error = realError;
  expect(logged.join()).toContain("500");
  expect(logged.join()).not.toContain("ada");
});

const site = { cliRelease: "v0.4.0", appStore: "https://apps.apple.com/app/id1234567", viewerPrice: "$19.99", repo: "https://github.com/heycupola/wrapper" };
const changelog = readFileSync(new URL("../../../CHANGELOG.md", import.meta.url), "utf8");

test("reads a release from the changelog", () => {
  const { summary, items } = changes(changelog, "0.4.0");
  expect(summary).toBe("Here is what changed:");
  expect(items).toHaveLength(5);
  expect(items[1]).toBe("Read sessions, devices and paired computers from scripts with `--json`.");
  expect(changes("# R\n\n## 1.0.0\n\nBig\none.\n\n- A\n  b\n- C\n\n## 0.9.0\n\n- D\n", "1.0.0")).toEqual({ summary: "Big one.", items: ["A b", "C"] });
  expect(() => changes(changelog, "9.9.9")).toThrow();
});

test("announces a release and the app once, an hour ahead", async () => {
  contacts.set("ada@example.com", { unsubscribed: false });
  const now = Date.UTC(2026, 11, 28);
  expect(await announce(announcements(site, changelog), now)).toHaveLength(2);
  expect(await announce(announcements(site, changelog), now)).toEqual([]);
  const sent = calls.filter((call) => call.method === "POST" && call.path === "/broadcasts");
  expect(sent.map((call) => call.body.name)).toEqual(["Wrapper 0.4.0", "Wrapper on the App Store"]);
  expect(sent[0].body).toMatchObject({ send: true, scheduled_at: "2026-12-28T01:00:00.000Z", segment_id: list.segment });
  expect(sent[0].body.html).toContain("{{{RESEND_UNSUBSCRIBE_URL}}}");
});

test("keeps old news as a draft while nobody is on the list", async () => {
  contacts.set("ada@example.com", { unsubscribed: true });
  await announce(announcements({ ...site, appStore: "" }, changelog));
  expect(broadcasts).toHaveLength(1);
  expect(calls.at(-1)!.body.send).toBeUndefined();
});

test("the form is translated everywhere", () => {
  for (const text of Object.values(news)) for (const value of Object.values(text)) expect(value).toBeTruthy();
});
