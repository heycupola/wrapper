import { sign } from "./jwt.js";

/** Google's notification service. Tests point `host` at a stand-in. */
export const fcm = { host: "https://fcm.googleapis.com" };

type Account = { project_id: string; client_email: string; private_key: string; token_uri: string };

function account(): Account | undefined {
  try {
    const value = JSON.parse(process.env.FCM_SERVICE_ACCOUNT ?? "");
    return value.project_id && value.client_email && value.private_key && value.token_uri ? value : undefined;
  } catch {
    return undefined;
  }
}

export const ready = () => Boolean(account());

let access: { value: string; until: number; from: string } | undefined;

async function authorize(account: Account) {
  const now = Math.floor(Date.now() / 1000);
  if (access && access.from === account.client_email && access.until - now > 60) return access.value;
  const assertion = await sign(
    "RS256",
    account.private_key,
    { typ: "JWT" },
    {
      iss: account.client_email,
      scope: "https://www.googleapis.com/auth/firebase.messaging",
      aud: account.token_uri,
      iat: now,
      exp: now + 3600,
    },
  );
  const reply = await fetch(account.token_uri, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({ grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion }),
    signal: AbortSignal.timeout(8000),
  });
  if (!reply.ok) throw new Error(`Google refused the service account (${reply.status}).`);
  const { access_token, expires_in } = await reply.json();
  access = { value: access_token, until: now + Number(expires_in ?? 0), from: account.client_email };
  return access.value;
}

/** The relay's answer for one notification (GATEWAY.md section 4.5). */
export async function send(deviceToken: string, data: string) {
  const from = account();
  if (!from) return 503;
  const reply = await fetch(`${fcm.host}/v1/projects/${from.project_id}/messages:send`, {
    method: "POST",
    headers: { Authorization: `Bearer ${await authorize(from)}`, "Content-Type": "application/json" },
    body: JSON.stringify({ message: { token: deviceToken, data: { w: data }, android: { priority: "HIGH" } } }),
    signal: AbortSignal.timeout(8000),
  });
  if (reply.ok) return 204;
  if (reply.status === 404) return 410;
  if (reply.status === 429) return 429;
  if (reply.status === 401) access = undefined;
  console.error(`FCM answered ${reply.status}`);
  return 502;
}
