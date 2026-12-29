import { createHash } from "node:crypto";
import { addressRemoved, confirmAddress, welcome } from "../../../../packages/email/src/index.js";
import { list } from "./config.js";
import { resend, send } from "./resend.js";
import { confirmExpiry, seal } from "./token.js";

const hash = (value: string) => createHash("sha256").update(value).digest("hex").slice(0, 32);
const contact = (email: string) => `/contacts/${encodeURIComponent(email)}`;

/** The address in its stored form, or undefined when it can't be one. */
export function normalize(value: unknown): string | undefined {
  if (typeof value !== "string") return;
  const email = value.trim().toLowerCase();
  if (email.length <= 254 && /^[^\s@<>(),;:"\\]+@[^\s@<>(),;:"\\]+\.[^\s@<>(),;:"\\.]{2,}$/.test(email)) return email;
}

/** Stores nothing. An address gets at most one of these a day. */
export async function askToConfirm(email: string, now = Date.now()) {
  const token = seal("confirm", email, confirmExpiry(now));
  await send(email, confirmAddress({ confirmUrl: `${list.url}/confirm/#${token}` }), `confirm/${hash(token)}`);
}

/**
 * Adds a confirmed address and gives the token that removes it, for the page.
 * Only someone who was not on the list is welcomed.
 */
export async function join(email: string) {
  const token = seal("unsubscribe", email);
  const existing = await resend<{ unsubscribed: boolean }>("GET", contact(email));
  if (existing && !existing.unsubscribed) return { leave: token };
  if (existing) {
    await resend("POST", `${contact(email)}/segments/${list.segment}`);
    await resend("PATCH", contact(email), { unsubscribed: false });
  } else {
    await resend("POST", "/contacts", { email, unsubscribed: false, segments: [{ id: list.segment }] });
  }
  if (!list.postalAddress) return { leave: token };
  const unsubscribeUrl = `${list.url}/unsubscribe/#${token}`;
  await send(email, welcome({ list: { unsubscribeUrl, postalAddress: list.postalAddress } }), `welcome/${hash(token)}`, {
    // Mail apps show their own unsubscribe button, which posts to this address.
    "List-Unsubscribe": `<${list.url}/api/unsubscribe?token=${token}>`,
    "List-Unsubscribe-Post": "List-Unsubscribe=One-Click",
  });
  return { leave: token };
}

/** Deletes the address and says so, once. */
export async function leave(email: string) {
  if (!(await resend("DELETE", contact(email)))) return;
  await send(email, addressRemoved({ signUpUrl: `${list.url}/#news` }), `goodbye/${hash(email)}`);
}
