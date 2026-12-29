import type { Email } from "../../../../packages/email/src/index.js";
import { list } from "./config.js";

export class ResendError extends Error {
  constructor(readonly status: number, path: string, detail: string) {
    super(`Resend answered ${status} to ${path}: ${detail}`);
  }
}

/** One call to the Resend API. A 404 gives undefined. */
export async function resend<T = unknown>(method: string, path: string, body?: unknown, headers: Record<string, string> = {}): Promise<T | undefined> {
  const response = await fetch(`https://api.resend.com${path}`, {
    method,
    headers: { Authorization: `Bearer ${process.env.RESEND_API_KEY}`, "Content-Type": "application/json", ...headers },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(10_000),
  });
  if (response.status === 404) return;
  if (!response.ok) {
    // The route, without the address that some paths hold.
    const { name } = (await response.json().catch(() => ({}))) as { name?: string };
    throw new ResendError(response.status, `${method} /${path.split("/")[1]}`, name ?? "unknown error");
  }
  return (await response.json()) as T;
}

/** Sends one email. The same key sends at most once in 24 hours. */
export function send(to: string, email: Email, idempotencyKey: string, headers?: Record<string, string>) {
  return resend("POST", "/emails", { from: list.from, reply_to: list.replyTo, to, ...email, headers }, { "Idempotency-Key": idempotencyKey });
}
