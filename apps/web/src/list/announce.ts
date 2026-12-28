import { appAvailable, type Email, release, resendUnsubscribeUrl } from "../../../../packages/email/src/index.js";
import { list } from "./config.js";
import { resend } from "./resend.js";

export type Announcement = { name: string; email: Email };

const mailing = () => ({ unsubscribeUrl: resendUnsubscribeUrl, postalAddress: list.postalAddress });

/** The version's section in CHANGELOG.md: an optional first paragraph and its list items. */
export function changes(changelog: string, version: string) {
  const section = changelog.split(/^## /m).find((part) => part.split("\n", 1)[0].trim() === version);
  if (!section) throw new Error(`CHANGELOG.md has no section for ${version}`);
  const words = (text: string) => text.replace(/\[([^\]]+)\]\([^)\s]+\)/g, "$1").replace(/\s+/g, " ").trim();
  const intro = section.slice(section.indexOf("\n")).split(/^(?:#|- )/m, 1)[0];
  const items = [...section.matchAll(/^- (.+(?:\n {2,}.+)*)/gm)].map((match) => words(match[1]));
  if (!items.length) throw new Error(`CHANGELOG.md lists no changes for ${version}`);
  return { summary: words(intro) || "Here is what changed:", items };
}

/** What the published site says is out. */
export function announcements(site: { cliRelease: string; appStore: string; viewerPrice: string; repo: string }, changelog: string): Announcement[] {
  const found: Announcement[] = [];
  if (site.cliRelease) {
    const version = site.cliRelease.slice(1);
    const { summary, items } = changes(changelog, version);
    found.push({
      name: `Wrapper ${version}`,
      email: release({ version, summary, changes: items, url: `${site.repo}/releases/tag/${site.cliRelease}`, list: mailing() }),
    });
  }
  if (site.appStore) {
    found.push({
      name: "Wrapper on the App Store",
      email: appAvailable({ appStoreUrl: site.appStore, price: site.viewerPrice, list: mailing() }),
    });
  }
  return found;
}

/** Every broadcast's name. Resend is the only record of what went out. */
async function announced() {
  const names = new Set<string>();
  let after = "";
  for (;;) {
    const page = await resend<{ data: { id: string; name: string }[]; has_more?: boolean }>("GET", `/broadcasts?limit=100${after}`);
    if (!page) throw new Error("Resend has no list of broadcasts");
    for (const item of page.data) names.add(item.name);
    if (!page.has_more || !page.data.length) return names;
    after = `&after=${page.data[page.data.length - 1].id}`;
  }
}

/**
 * Sends each announcement once, an hour from now, so the site is live first
 * and there is time to cancel it in Resend. With nobody on the list it stays a
 * draft, so people who sign up later don't get old news.
 */
export async function announce(items: Announcement[], now = Date.now()) {
  const names = await announced();
  const due = items.filter((item) => !names.has(item.name));
  if (!due.length) return [];
  const members = await resend<{ data: { unsubscribed: boolean }[]; has_more?: boolean }>("GET", `/segments/${list.segment}/contacts?limit=100`);
  if (!members) throw new Error("The segment is missing in Resend");
  const send = Boolean(members.has_more) || members.data.some((member) => !member.unsubscribed);
  for (const { name, email } of due) {
    await resend("POST", "/broadcasts", {
      name,
      segment_id: list.segment,
      from: list.from,
      reply_to: list.replyTo,
      ...email,
      ...(send && { send, scheduled_at: new Date(now + 3_600_000).toISOString() }),
    });
  }
  return due.map(({ name }) => `${name}: ${send ? "goes out in an hour" : "nobody to tell, kept as a draft"}`);
}
