import { afterAll, afterEach, beforeAll, beforeEach, expect, test } from "bun:test";
import { createServer, type Http2Server } from "node:http2";
import { POST } from "../api/push";
import { apns } from "../src/push/apns";

type Seen = { path: string; headers: Record<string, any>; body: any };
let server: Http2Server;
let seen: Seen[];
let reply: { status: number; body: string };
let apple: CryptoKeyPair;
let google: CryptoKeyPair;
let calls: { url: string; init: RequestInit }[];
const realFetch = globalThis.fetch;
const realHosts = { ...apns.hosts };
const data = "A".repeat(60);
const device = "ab".repeat(32);

const pem = async (key: CryptoKey) =>
  `-----BEGIN PRIVATE KEY-----\n${Buffer.from(await crypto.subtle.exportKey("pkcs8", key)).toString("base64")}\n-----END PRIVATE KEY-----\n`;

const parts = (jwt: string) => {
  const [header, claims, signature] = jwt.split(".");
  return {
    header: JSON.parse(Buffer.from(header, "base64url").toString()),
    claims: JSON.parse(Buffer.from(claims, "base64url").toString()),
    signed: new TextEncoder().encode(`${header}.${claims}`),
    signature: Buffer.from(signature, "base64url"),
  };
};

beforeAll(async () => {
  apple = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
  google = await crypto.subtle.generateKey(
    { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
    true,
    ["sign", "verify"],
  );
  /** The part of Apple's service that the relay uses. */
  server = createServer((request, response) => {
    let text = "";
    request.on("data", (chunk) => (text += chunk));
    request.on("end", () => {
      seen.push({ path: request.url, headers: request.headers, body: JSON.parse(text) });
      response.writeHead(reply.status, { "content-type": "application/json" });
      response.end(reply.body);
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address() as { port: number };
  apns.hosts.production = `http://127.0.0.1:${port}`;
  apns.hosts.sandbox = `http://127.0.0.1:${port}/sandbox`;
});
afterAll(() => {
  server.close();
  Object.assign(apns.hosts, realHosts);
});

beforeEach(async () => {
  seen = [];
  calls = [];
  reply = { status: 200, body: "" };
  process.env.APNS_KEY = await pem(apple.privateKey);
  process.env.APNS_KEY_ID = "KEY1234567";
  process.env.APNS_TEAM_ID = "TEAM123456";
  delete process.env.APNS_TOPIC;
  process.env.FCM_SERVICE_ACCOUNT = JSON.stringify({
    project_id: "wrapper-test",
    client_email: "relay@wrapper-test.iam.gserviceaccount.com",
    private_key: await pem(google.privateKey),
    token_uri: "https://oauth2.googleapis.com/token",
  });
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

const post = (body: unknown, headers: Record<string, string> = {}) =>
  POST(
    new Request("https://wrapper.sh/api/push", {
      method: "POST",
      headers: { "Content-Type": "application/json", ...headers },
      body: typeof body === "string" ? body : JSON.stringify(body),
    }),
  );
const message = (extra: object = {}) => ({ v: 1, service: "apns", token: device, data, ...extra });

test("passes a sealed notification to Apple without reading it", async () => {
  const response = await post(message());
  expect(response.status).toBe(204);
  expect(response.headers.get("Cache-Control")).toBe("no-store");
  expect(await response.text()).toBe("");
  expect(seen).toHaveLength(1);
  const [{ path, headers, body }] = seen;
  expect(path).toBe(`/3/device/${device}`);
  expect(headers["apns-topic"]).toBe("sh.wrapper.mobile");
  expect(headers["apns-push-type"]).toBe("alert");
  expect(headers["apns-priority"]).toBe("10");
  expect(Number(headers["apns-expiration"])).toBeGreaterThan(Date.now() / 1000);
  expect(body).toEqual({
    aps: { alert: { "loc-key": "An agent is waiting for you." }, sound: "default", "mutable-content": 1 },
    w: data,
  });
  const jwt = parts(String(headers.authorization).replace("bearer ", ""));
  expect(jwt.header).toEqual({ alg: "ES256", kid: "KEY1234567" });
  expect(jwt.claims.iss).toBe("TEAM123456");
  expect(
    await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, apple.publicKey, jwt.signature, jwt.signed),
  ).toBe(true);

  // The provider token is made once, and a development build goes to the other host.
  process.env.APNS_TOPIC = "sh.wrapper.mobile.dev";
  expect((await post(message({ sandbox: true }))).status).toBe(204);
  expect(seen[1].headers.authorization).toBe(headers.authorization);
  expect(seen[1].headers["apns-topic"]).toBe("sh.wrapper.mobile.dev");
});

test("says when a token is gone and when Apple is busy or down", async () => {
  for (const [status, body, expected] of [
    [410, '{"reason":"Unregistered"}', 410],
    [400, '{"reason":"BadDeviceToken"}', 410],
    [400, '{"reason":"DeviceTokenNotForTopic"}', 410],
    [400, '{"reason":"PayloadTooLarge"}', 502],
    [429, '{"reason":"TooManyRequests"}', 429],
    [403, '{"reason":"InvalidProviderToken"}', 502],
    [500, "", 502],
  ] as const) {
    reply = { status, body };
    expect((await post(message())).status).toBe(expected);
  }
  const closed = apns.hosts.production;
  apns.hosts.production = "http://127.0.0.1:1";
  expect((await post(message())).status).toBe(502);
  apns.hosts.production = closed;
});

test("refuses what is not a notification from a gateway", async () => {
  for (const body of [
    message({ v: 2 }),
    message({ service: "email" }),
    message({ token: "has space" }),
    message({ token: "x".repeat(1025) }),
    message({ token: "not-hex" }),
    message({ data: "short" }),
    message({ data: "A".repeat(1367) }),
    message({ data: `${"A".repeat(59)}=` }),
    message({ sandbox: "yes" }),
    { v: 1 },
    "not json",
    "[]",
  ]) {
    expect((await post(body)).status).toBe(400);
  }
  expect((await post(message(), { Origin: "https://example.com" })).status).toBe(403);
  expect((await post(message(), { "Sec-Fetch-Site": "same-origin" })).status).toBe(403);
  expect((await post(message(), { "Content-Type": "text/plain" })).status).toBe(415);
  expect(seen).toHaveLength(0);

  delete process.env.APNS_KEY;
  expect((await post(message())).status).toBe(503);
  process.env.FCM_SERVICE_ACCOUNT = "{}";
  expect((await post(message({ service: "fcm", token: "f:1" }))).status).toBe(503);
});

test("passes a sealed notification to Google", async () => {
  let status = 200;
  globalThis.fetch = (async (input: string, init: RequestInit) => {
    calls.push({ url: String(input), init });
    if (String(input).includes("oauth2")) return Response.json({ access_token: "ya29.test", expires_in: 3599 });
    return Response.json({}, { status });
  }) as typeof fetch;
  const token = "dQw4:APA91b_x-y.z";
  expect((await post(message({ service: "fcm", token }))).status).toBe(204);
  expect(calls.map((call) => call.url)).toEqual([
    "https://oauth2.googleapis.com/token",
    "https://fcm.googleapis.com/v1/projects/wrapper-test/messages:send",
  ]);
  const jwt = parts(new URLSearchParams(String(calls[0].init.body)).get("assertion")!);
  expect(jwt.header).toEqual({ alg: "RS256", typ: "JWT" });
  expect(jwt.claims.iss).toBe("relay@wrapper-test.iam.gserviceaccount.com");
  expect(jwt.claims.scope).toBe("https://www.googleapis.com/auth/firebase.messaging");
  expect(
    await crypto.subtle.verify({ name: "RSASSA-PKCS1-v1_5" }, google.publicKey, jwt.signature, jwt.signed),
  ).toBe(true);
  expect(new Headers(calls[1].init.headers).get("Authorization")).toBe("Bearer ya29.test");
  expect(JSON.parse(String(calls[1].init.body))).toEqual({
    message: { token, data: { w: data }, android: { priority: "HIGH" } },
  });

  // The access token is kept, and Google's answers become the relay's.
  for (const [from, expected] of [
    [404, 410],
    [429, 429],
    [400, 502],
    [503, 502],
  ]) {
    status = from;
    expect((await post(message({ service: "fcm", token }))).status).toBe(expected);
  }
  expect(calls.filter((call) => call.url.includes("oauth2"))).toHaveLength(1);
});
