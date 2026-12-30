import { connect } from "node:http2";
import { sign } from "./jwt.js";

/** Apple's notification service. Tests point `hosts` at a stand-in. */
export const apns = {
  hosts: { production: "https://api.push.apple.com", sandbox: "https://api.sandbox.push.apple.com" },
  /** Shown when the app cannot open `data`. The app's own languages translate it. */
  text: "An agent is waiting for you.",
};

export const ready = () =>
  Boolean(process.env.APNS_KEY && process.env.APNS_KEY_ID && process.env.APNS_TEAM_ID);

let token: { value: string; made: number; from: string } | undefined;

/** Apple accepts a provider token for an hour and refuses a new one more often than every 20 minutes. */
async function provider() {
  const now = Math.floor(Date.now() / 1000);
  const from = `${process.env.APNS_KEY_ID}:${process.env.APNS_TEAM_ID}`;
  if (!token || token.from !== from || now - token.made > 40 * 60) {
    const value = await sign(
      "ES256",
      process.env.APNS_KEY!,
      { kid: process.env.APNS_KEY_ID! },
      { iss: process.env.APNS_TEAM_ID, iat: now },
    );
    token = { value, made: now, from };
  }
  return token.value;
}

function post(origin: string, path: string, headers: Record<string, string>, body: string) {
  return new Promise<{ status: number; text: string }>((resolve, reject) => {
    const session = connect(origin);
    const fail = (error: Error) => {
      session.destroy();
      reject(error);
    };
    session.on("error", fail);
    session.setTimeout(8000, () => fail(new Error("Apple did not answer in time.")));
    const request = session.request({ ":method": "POST", ":path": path, ...headers });
    let status = 0;
    let text = "";
    request.setEncoding("utf8");
    request.on("response", (reply) => (status = Number(reply[":status"])));
    request.on("data", (chunk) => (text += chunk));
    request.on("error", fail);
    request.on("end", () => {
      session.close();
      resolve({ status, text });
    });
    request.end(body);
  });
}

/** The relay's answer for one notification (GATEWAY.md section 4.5). */
export async function send(deviceToken: string, data: string, sandbox: boolean) {
  if (!/^[0-9a-f]{64,200}$/i.test(deviceToken)) return 400;
  const body = JSON.stringify({
    aps: { alert: { "loc-key": apns.text }, sound: "default", "mutable-content": 1 },
    w: data,
  });
  const { status, text } = await post(
    sandbox ? apns.hosts.sandbox : apns.hosts.production,
    `/3/device/${deviceToken}`,
    {
      authorization: `bearer ${await provider()}`,
      "apns-topic": process.env.APNS_TOPIC || "sh.wrapper.mobile",
      "apns-push-type": "alert",
      "apns-priority": "10",
      "apns-expiration": String(Math.floor(Date.now() / 1000) + 3600),
      "content-type": "application/json",
    },
    body,
  );
  if (status === 200) return 204;
  let reason = "";
  try {
    reason = String(JSON.parse(text).reason ?? "");
  } catch {}
  if (status === 410 || reason === "BadDeviceToken" || reason === "DeviceTokenNotForTopic") return 410;
  if (status === 429) return 429;
  // Never the token: only what Apple said about it.
  console.error(`APNs answered ${status} ${reason}`);
  return 502;
}
