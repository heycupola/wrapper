import { createCipheriv, createDecipheriv, createHash, createHmac } from "node:crypto";

/**
 * Links in emails carry the address, encrypted, so no database has to hold
 * people who have not confirmed yet. The same input gives the same token: a
 * repeated sign-up then makes the same email, which Resend sends only once.
 *
 * The key comes from the Resend key. Replacing that key ends every open link.
 */
export type Purpose = "confirm" | "unsubscribe";

const day = 86_400_000;

function key() {
  const secret = process.env.RESEND_API_KEY;
  if (!secret) throw new Error("RESEND_API_KEY is not set");
  return createHash("sha256").update(`wrapper mailing list\0${secret}`).digest();
}

/** A confirm link lasts until the end of the UTC day two days ahead: 48 to 72 hours. */
export const confirmExpiry = (now = Date.now()) => (Math.floor(now / day) + 3) * day;

export function seal(purpose: Purpose, email: string, expires = 0) {
  const text = JSON.stringify([purpose, email, expires]);
  const secret = key();
  const iv = createHmac("sha256", secret).update(text).digest().subarray(0, 12);
  const cipher = createCipheriv("aes-256-gcm", secret, iv);
  const sealed = Buffer.concat([cipher.update(text, "utf8"), cipher.final()]);
  return Buffer.concat([iv, cipher.getAuthTag(), sealed]).toString("base64url");
}

/** The address in a token, or undefined when it is forged, expired or for something else. */
export function open(purpose: Purpose, token: unknown, now = Date.now()): string | undefined {
  if (typeof token !== "string" || token.length > 1024) return;
  const secret = key();
  try {
    const data = Buffer.from(token, "base64url");
    const decipher = createDecipheriv("aes-256-gcm", secret, data.subarray(0, 12), { authTagLength: 16 });
    decipher.setAuthTag(data.subarray(12, 28));
    const text = Buffer.concat([decipher.update(data.subarray(28)), decipher.final()]).toString("utf8");
    const [forPurpose, email, expires] = JSON.parse(text);
    if (forPurpose === purpose && (!expires || now < expires)) return email;
  } catch {
    // Not one of our tokens.
  }
}
