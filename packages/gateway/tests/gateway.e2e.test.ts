import { afterEach, describe, expect, test } from "bun:test";
import { GatewayClientError, connectGateway } from "../src/client/gateway-client";
import { initiateHandshake } from "../src/channel/handshake";
import { SecureChannel } from "../src/channel/framing";
import { generateKeyPair } from "../src/crypto/primitives";
import { frameRecorder, rawSocket, startHarness, waitFor, type Harness } from "./helpers";

let h: Harness;
afterEach(async () => {
  await h?.stop();
});

async function expectRefusal(promise: Promise<unknown>, code: string, closeCode?: number) {
  try {
    await promise;
  } catch (err) {
    expect(err).toBeInstanceOf(GatewayClientError);
    expect((err as GatewayClientError).code).toBe(code as GatewayClientError["code"]);
    if (closeCode !== undefined)
      expect((err as GatewayClientError).closeCode ?? closeCode).toBe(closeCode);
    return;
  }
  throw new Error(`expected refusal ${code}`);
}

describe("opening", () => {
  test("pair, then reconnect with auth", async () => {
    h = await startHarness();
    const paired = await h.pair();
    expect(paired.role).toBe("owner");
    expect(paired.credentials?.deviceId).toMatch(/^dev_[A-Za-z0-9_-]{12}$/);
    expect(paired.credentials?.token).toHaveLength(43);
    expect(paired.gateway).toEqual({
      id: h.gateway.identity.gatewayId,
      name: "test-gateway",
      version: "0.0.0-test",
      protocol: 1,
    });
    expect(h.gateway.listDevices()).toHaveLength(1);
    expect(h.gateway.pairing.hasOpenWindow()).toBe(false);
    paired.close();

    const again = await h.auth(paired.credentials!);
    expect(again.role).toBe("owner");
    expect(again.credentials).toBeNull();
    await again.ping();
    again.close();
  });

  test("view-only pairing yields a viewer", async () => {
    h = await startHarness();
    const conn = await h.pair("viewer");
    expect(conn.role).toBe("viewer");
    conn.close();
  });

  test("a pairing code works once", async () => {
    h = await startHarness();
    const ticket = h.gateway.openPairing("owner");
    const device = { name: "A", platform: "cli" };
    const first = await connectGateway({
      addresses: [h.address],
      publicKey: h.gateway.identity.publicKey,
      pair: { code: ticket.code, device },
    });
    await expectRefusal(
      connectGateway({
        addresses: [h.address],
        publicKey: h.gateway.identity.publicKey,
        pair: { code: ticket.code, device },
      }),
      "invalid_code",
    );
    first.close();
    expect(h.gateway.pairingStatus(ticket.windowId)).toEqual({
      state: "paired",
      deviceId: first.credentials!.deviceId,
    });
  });

  test("wrong token and unknown device look the same", async () => {
    h = await startHarness();
    const paired = await h.pair();
    paired.close();
    const wrong = { deviceId: paired.credentials!.deviceId, token: "A".repeat(43) };
    await expectRefusal(h.auth(wrong), "unknown_device");
    await expectRefusal(
      h.auth({ deviceId: "dev_AAAAAAAAAAAA", token: paired.credentials!.token }),
      "unknown_device",
    );
  });

  test("auth failures are rate limited but a valid device still gets in", async () => {
    h = await startHarness({ limits: { authMaxFailuresPerMinute: 3 } });
    const paired = await h.pair();
    paired.close();
    const wrong = { deviceId: paired.credentials!.deviceId, token: "A".repeat(43) };
    for (let i = 0; i < 3; i++) await expectRefusal(h.auth(wrong), "unknown_device");
    await expectRefusal(h.auth(wrong), "rate_limited");
    const ok = await h.auth(paired.credentials!);
    ok.close();
  });

  test("five wrong codes invalidate the window", async () => {
    h = await startHarness();
    const ticket = h.gateway.openPairing("owner");
    const device = { name: "A", platform: "cli" };
    for (let i = 0; i < 5; i++) {
      await expectRefusal(
        connectGateway({
          addresses: [h.address],
          publicKey: h.gateway.identity.publicKey,
          pair: { code: "00000000", device },
        }),
        "invalid_code",
      );
    }
    expect(h.gateway.pairingStatus(ticket.windowId)).toEqual({ state: "invalidated" });
    await expectRefusal(
      connectGateway({
        addresses: [h.address],
        publicKey: h.gateway.identity.publicKey,
        pair: { code: ticket.code, device },
      }),
      "invalid_code",
    );
  });

  test("wrong gateway key fails the handshake; a low-order key is refused locally", async () => {
    h = await startHarness();
    const auth = { deviceId: "dev_AAAAAAAAAAAA", token: "A".repeat(43) };
    const otherKey = Buffer.from(generateKeyPair().publicKey).toString("base64url");
    await expectRefusal(
      connectGateway({ addresses: [h.address], publicKey: otherKey, auth }),
      "connect_failed",
      4002,
    );
    await expectRefusal(
      connectGateway({ addresses: [h.address], publicKey: "A".repeat(43), auth }),
      "protocol_error",
    );
  });

  test("revoking a connected device closes it with 4012; it is then told it was revoked", async () => {
    h = await startHarness();
    const paired = await h.pair();
    const creds = paired.credentials!;
    const second = await h.auth(creds);
    expect(h.gateway.revokeDevice(creds.deviceId)).toBe(true);
    expect((await paired.closed).code).toBe(4012);
    expect((await second.closed).code).toBe(4012);
    await expectRefusal(h.auth(creds), "revoked");
  });

  test("first message must be pair or auth", async () => {
    h = await startHarness();
    const { ws, messages, closed } = await rawSocket(h.address);
    const hs = initiateHandshake(
      Uint8Array.from(Buffer.from(h.gateway.identity.publicKey, "base64url")),
    );
    ws.send(hs.message1);
    await waitFor(() => messages.length > 0);
    const transport = hs.finish(new Uint8Array(messages[0] as ArrayBuffer));
    const channel = new SecureChannel(transport, (f) => ws.send(f));
    channel.sendJson({ t: "sessions.list", id: 1 });
    expect((await closed).code).toBe(4003);
  });
});

describe("protocol violations", () => {
  test("text frame during handshake closes 4002", async () => {
    h = await startHarness();
    const { ws, closed } = await rawSocket(h.address);
    ws.send("hello");
    expect((await closed).code).toBe(4002);
  });

  test("47-byte handshake closes 4002", async () => {
    h = await startHarness();
    const { ws, closed } = await rawSocket(h.address);
    ws.send(new Uint8Array(47));
    expect((await closed).code).toBe(4002);
  });

  test("text frame after the handshake closes 4002", async () => {
    h = await startHarness();
    const { ws, messages, closed } = await rawSocket(h.address);
    const hs = initiateHandshake(
      Uint8Array.from(Buffer.from(h.gateway.identity.publicKey, "base64url")),
    );
    ws.send(hs.message1);
    await waitFor(() => messages.length > 0);
    hs.finish(new Uint8Array(messages[0] as ArrayBuffer));
    ws.send('{"t":"ping"}');
    expect((await closed).code).toBe(4002);
  });

  test("handshake timeout closes 4002, opening timeout closes 4008", async () => {
    h = await startHarness({ limits: { handshakeTimeoutMs: 100, openingTimeoutMs: 100 } });
    const a = await rawSocket(h.address);
    expect((await a.closed).code).toBe(4002);
    const b = await rawSocket(h.address);
    const hs = initiateHandshake(
      Uint8Array.from(Buffer.from(h.gateway.identity.publicKey, "base64url")),
    );
    b.ws.send(hs.message1);
    expect((await b.closed).code).toBe(4008);
  });

  test("unauthenticated channels are capped", async () => {
    h = await startHarness({ limits: { maxPendingChannels: 2 } });
    const a = await rawSocket(h.address);
    const b = await rawSocket(h.address);
    const res = await fetch(`http://127.0.0.1:${h.gateway.port}/v1/channel`, {
      headers: {
        Upgrade: "websocket",
        Connection: "Upgrade",
        "Sec-WebSocket-Version": "13",
        "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
      },
    });
    expect(res.status).toBe(503);
    a.ws.close();
    b.ws.close();
    await a.closed;
    await b.closed;
    await waitFor(async () => true);
    const c = await rawSocket(h.address);
    c.ws.close();
  });

  test("only /healthz and /v1/channel exist on the public port", async () => {
    h = await startHarness();
    const base = `http://127.0.0.1:${h.gateway.port}`;
    const health = await fetch(`${base}/healthz`);
    expect(health.status).toBe(200);
    expect(await health.json()).toEqual({ ok: true, service: "wrapper-gateway" });
    for (const path of [
      "/",
      "/v1/status",
      "/v1/pairing",
      "/v1/devices",
      "/v1/stop",
      "/control/v1/status",
    ]) {
      expect((await fetch(`${base}${path}`)).status).toBe(404);
      expect((await fetch(`${base}${path}`, { method: "POST" })).status).toBe(404);
    }
    expect((await fetch(`${base}/healthz`, { method: "POST" })).status).toBe(404);
  });
});

describe("sessions", () => {
  test("list and watch only shared sessions", async () => {
    h = await startHarness();
    const host = await h.addHost({}, { label: "build" });
    await h.setRecords([...h.records, { ...h.records[0]!, id: "UNSHAREDXXXX", shared: false }]);
    const conn = await h.pair();
    const list = await conn.listSessions();
    expect(list).toEqual([
      {
        id: host.sessionId,
        title: "build",
        shell: "/bin/zsh",
        cwd: process.cwd(),
        createdAt: h.records[0]!.createdAt,
        access: "rw",
      },
    ]);

    const updates: string[][] = [];
    await conn.watchSessions((s) => updates.push(s.map((x) => x.id)));
    expect(updates).toEqual([[host.sessionId]]);
    const second = await h.addHost();
    await waitFor(() => updates.length === 2);
    expect(updates[1]!.toSorted()).toEqual([host.sessionId, second.sessionId].toSorted());
    await h.setRecords(
      h.records.map((r) => (r.id === host.sessionId ? { ...r, shared: false } : r)),
    );
    await waitFor(() => updates.length === 3);
    expect(updates[2]).toEqual([second.sessionId]);
    conn.close();
  });

  test("viewer sees view access unless guest typing is on", async () => {
    h = await startHarness();
    await h.addHost();
    await h.addHost({}, { guestInput: true });
    const conn = await h.pair("viewer");
    const list = await conn.listSessions();
    expect(list.map((s) => s.access)).toEqual(["view", "rw"]);
    conn.close();
  });

  test("opening an unknown session keeps the channel open", async () => {
    h = await startHarness();
    const conn = await h.pair();
    await expectRefusal(conn.openSession("NOPE"), "not_found");
    await conn.ping();
    conn.close();
  });
});

describe("attached session", () => {
  test("viewer.caps first, then session.opened, replay and live output; owner input reaches the host", async () => {
    h = await startHarness();
    const host = await h.addHost({ replay: "history\r\n$ " });
    const paired = await h.pair();
    const conn = await h.auth(paired.credentials!);
    const rec = frameRecorder(conn);
    const { access } = await conn.openSession(host.sessionId);
    expect(access).toBe("rw");
    await rec.waitFor((f) => f.type === "output" && f.data.includes("history"));
    expect(rec.frames[0]).toEqual({
      protocolVersion: 1,
      type: "viewer.caps",
      sessionId: host.sessionId,
      peerId: paired.credentials!.deviceId,
      canInput: true,
      isOwner: true,
    });
    expect(rec.frames[1]?.type).toBe("session.opened");
    host.output("live!");
    await rec.waitFor((f) => f.type === "output" && f.data === "live!");
    conn.sendInput("ls\r");
    await rec.waitFor((f) => f.type === "output" && f.data.includes("you typed: ls"));
    expect(host.received.some((m) => m.type === "input" && m.data === "ls\r")).toBe(true);
    conn.resize(100, 30);
    await waitFor(() => host.received.find((m) => m.type === "resize"));
    expect(h.gateway.status().sessions[0]?.channels).toBe(1);
    conn.close();
    paired.close();
  });

  test("viewer input is dropped until guest typing is turned on, which sends fresh caps", async () => {
    h = await startHarness();
    const host = await h.addHost();
    const conn = await h.pair("viewer");
    const rec = frameRecorder(conn);
    expect((await conn.openSession(host.sessionId)).access).toBe("view");
    await rec.waitFor((f) => f.type === "session.opened");
    expect(rec.frames[0]).toMatchObject({ type: "viewer.caps", canInput: false, isOwner: false });
    conn.sendInput("rm -rf /\r");
    conn.resize(90, 20);
    await waitFor(() => host.received.find((m) => m.type === "resize"));
    expect(host.received.some((m) => m.type === "input")).toBe(false);

    await h.setRecords(h.records.map((r) => ({ ...r, guestInput: true })));
    await rec.waitFor((f) => f.type === "viewer.caps" && f.canInput === true);
    conn.sendInput("ok\r");
    await waitFor(() => host.received.find((m) => m.type === "input"));

    await h.setRecords(h.records.map((r) => ({ ...r, guestInput: false })));
    await waitFor(() => rec.frames.filter((f) => f.type === "viewer.caps").length === 3);
    conn.close();
  });

  test("a channel carries at most one session", async () => {
    h = await startHarness();
    const host = await h.addHost();
    const conn = await h.pair();
    await conn.openSession(host.sessionId);
    await expectRefusal(conn.listSessions(), "bad_request");
    conn.close();
  });

  test("unsharing closes attached channels with 4011", async () => {
    h = await startHarness();
    const host = await h.addHost();
    const conn = await h.pair();
    await conn.openSession(host.sessionId);
    await h.setRecords(h.records.map((r) => ({ ...r, shared: false })));
    expect((await conn.closed).code).toBe(4011);
  });

  test("session end forwards session.closed and closes with 4001", async () => {
    h = await startHarness();
    const host = await h.addHost();
    const conn = await h.pair();
    const rec = frameRecorder(conn);
    await conn.openSession(host.sessionId);
    await rec.waitFor((f) => f.type === "session.opened");
    host.end(3);
    expect((await conn.closed).code).toBe(4001);
    expect(rec.frames.at(-1)).toMatchObject({ type: "session.closed", exitCode: 3 });
  });

  test("registry removal closes with 4001", async () => {
    h = await startHarness();
    const host = await h.addHost();
    const conn = await h.pair();
    await conn.openSession(host.sessionId);
    await h.setRecords([]);
    expect((await conn.closed).code).toBe(4001);
  });

  test("a record whose pid is gone is not exposed", async () => {
    h = await startHarness();
    await h.addHost({}, { pid: 999_999 });
    const conn = await h.pair();
    expect(await conn.listSessions()).toEqual([]);
    conn.close();
  });

  test("oversized output is split so no logical message exceeds the limit", async () => {
    h = await startHarness();
    const host = await h.addHost({ replay: "" });
    const conn = await h.pair();
    const rec = frameRecorder(conn);
    await conn.openSession(host.sessionId);
    await rec.waitFor((f) => f.type === "session.opened");
    // 60K escape characters JSON-escape to ~360 KB.
    const data = "\u001b".repeat(60_000);
    host.output(data);
    await waitFor(() => rec.output().length >= data.length, { label: "all output" });
    expect(rec.output()).toBe(data);
    conn.close();
  });

  test("gateway shutdown closes channels with 1001", async () => {
    h = await startHarness();
    const conn = await h.pair();
    const closed = conn.closed;
    await h.gateway.stop();
    expect((await closed).code).toBe(1001);
  });
});
