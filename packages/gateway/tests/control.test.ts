import { afterEach, describe, expect, test } from "bun:test";
import { existsSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { connectGateway } from "../src/client/gateway-client";
import { GatewayControlClient, GatewayControlError } from "../src/control/control-client";
import {
  ensureGatewayRunning,
  isGatewayRunning,
  runGatewayDaemon,
  type GatewayDaemon,
  type GatewayDaemonOptions,
} from "../src/lifecycle/daemon";
import {
  GatewayAlreadyRunningError,
  gatewayStatePath,
  readGatewayState,
} from "../src/lifecycle/state-file";
import { RegistrySessionSource } from "../src/sessions/registry-source";
import type { TunnelProvider, TunnelState } from "../src/tunnel/tunnel";
import {
  registryRecordFor,
  startFakeSessionHost,
  writeRegistry,
  type FakeSessionHost,
} from "../dev/fake-session-host";
import { tempDir, waitFor } from "./helpers";

let dir: string;
let daemon: GatewayDaemon | null = null;
const hosts: FakeSessionHost[] = [];

afterEach(async () => {
  await daemon?.stop();
  daemon = null;
  for (const h of hosts.splice(0)) await h.stop();
  rmSync(dir, { recursive: true, force: true });
});

class FakeTunnel implements TunnelProvider {
  readonly name = "fake";
  #state: TunnelState = { status: "off", url: null, error: null };
  #listeners = new Set<(s: TunnelState) => void>();
  start(): void {
    this.#set({ status: "running", url: "wss://fake-tunnel.trycloudflare.com", error: null });
  }
  async stop(): Promise<void> {
    this.#set({ status: "off", url: null, error: null });
  }
  state(): TunnelState {
    return this.#state;
  }
  onChange(l: (s: TunnelState) => void): () => void {
    this.#listeners.add(l);
    return () => this.#listeners.delete(l);
  }
  #set(s: TunnelState) {
    this.#state = s;
    for (const l of this.#listeners) l(s);
  }
}

function daemonOptions(over: Partial<GatewayDaemonOptions> = {}): GatewayDaemonOptions {
  const registryPath = join(dir, "state", "sessions.json");
  if (!existsSync(registryPath)) writeRegistry(registryPath, []);
  return {
    stateDir: join(dir, "state"),
    dataDir: join(dir, "config", "gateway"),
    port: 0,
    bind: "127.0.0.1",
    name: "test",
    version: "0.0.0-test",
    sessions: new RegistrySessionSource({ path: registryPath, pollIntervalMs: 50 }),
    hosts: ["wss://gateway.test"],
    interfaces: () => ({}),
    handleSignals: false,
    ...over,
  };
}

async function startDaemon(over: Partial<GatewayDaemonOptions> = {}) {
  daemon = await runGatewayDaemon(daemonOptions(over));
  const control = new GatewayControlClient({
    port: daemon.state.controlPort,
    token: daemon.state.controlToken,
  });
  return { daemon, control };
}

async function raw(port: number, path: string, init: RequestInit & { token?: string } = {}) {
  const headers = new Headers(init.headers);
  if (init.token) headers.set("authorization", `Bearer ${init.token}`);
  const res = await fetch(`http://127.0.0.1:${port}${path}`, { ...init, headers });
  return { status: res.status, body: (await res.json()) as { error?: { code: string } } };
}

describe("lifecycle", () => {
  test("publishes gateway.json (0600) and removes it on stop", async () => {
    dir = tempDir();
    const { daemon: d } = await startDaemon();
    const path = gatewayStatePath(join(dir, "state"));
    expect(statSync(path).mode & 0o777).toBe(0o600);
    expect(readGatewayState(join(dir, "state"))).toEqual(d.state);
    expect(d.state.pid).toBe(process.pid);
    const running = await isGatewayRunning(join(dir, "state"));
    expect(running?.state.port).toBe(d.gateway.port);
    expect(await d.stop()).toBe("requested");
    expect(existsSync(path)).toBe(false);
    expect(existsSync(join(dir, "state", "gateway.lock"))).toBe(false);
    expect(await isGatewayRunning(join(dir, "state"))).toBeNull();
    daemon = null;
  });

  test("refuses to start while a live gateway holds the lock", async () => {
    dir = tempDir();
    await startDaemon();
    await expect(runGatewayDaemon(daemonOptions())).rejects.toBeInstanceOf(
      GatewayAlreadyRunningError,
    );
    expect(await isGatewayRunning(join(dir, "state"))).not.toBeNull();
  });

  test("a stale lock and state file from a dead process are replaced", async () => {
    dir = tempDir();
    const opts = daemonOptions();
    writeFileSync(join(dir, "state", "gateway.lock"), '{"pid":999999}', { mode: 0o600 });
    writeFileSync(
      join(dir, "state", "gateway.json"),
      JSON.stringify({
        pid: 999_999,
        port: 1,
        startedAt: "x",
        version: "x",
        controlPort: 1,
        controlToken: "A".repeat(43),
      }),
      { mode: 0o600 },
    );
    expect(await isGatewayRunning(join(dir, "state"))).toBeNull();
    daemon = await runGatewayDaemon(opts);
    expect(readGatewayState(join(dir, "state"))?.pid).toBe(process.pid);
  });

  test("exits after the idle period, and not while something is shared", async () => {
    dir = tempDir();
    const host = startFakeSessionHost();
    hosts.push(host);
    const opts = daemonOptions({ idleExitMs: 150 });
    writeRegistry(join(dir, "state", "sessions.json"), [registryRecordFor(host)]);
    (opts.sessions as RegistrySessionSource).refresh();
    const d = (daemon = await runGatewayDaemon(opts));
    await Bun.sleep(400);
    expect(d.gateway.isIdle()).toBe(false);
    writeRegistry(join(dir, "state", "sessions.json"), []);
    (opts.sessions as RegistrySessionSource).refresh();
    expect(await d.done).toBe("idle");
    expect(existsSync(gatewayStatePath(join(dir, "state")))).toBe(false);
    daemon = null;
  });

  test("an open pairing window keeps it alive until the window ends", async () => {
    dir = tempDir();
    const { daemon: d, control } = await startDaemon({ idleExitMs: 100 });
    const ticket = await control.openPairing();
    await Bun.sleep(300);
    expect(d.gateway.isIdle()).toBe(false);
    await control.cancelPairing(ticket.windowId);
    expect(await d.done).toBe("idle");
    daemon = null;
  });

  test("ensureGatewayRunning spawns once and waits for the state file", async () => {
    dir = tempDir();
    let spawned = 0;
    const running = await ensureGatewayRunning({
      stateDir: join(dir, "state"),
      spawn: () => {
        spawned++;
        void runGatewayDaemon(daemonOptions()).then((d) => (daemon = d));
      },
    });
    expect(spawned).toBe(1);
    expect((await running.control.status()).pid).toBe(process.pid);
    await ensureGatewayRunning({ stateDir: join(dir, "state"), spawn: () => void spawned++ });
    expect(spawned).toBe(1);
  });

  test("ensureGatewayRunning fails when nothing starts", async () => {
    dir = tempDir();
    await expect(
      ensureGatewayRunning({ stateDir: join(dir, "state"), spawn: () => {}, timeoutMs: 200 }),
    ).rejects.toThrow("did not start");
  });
});

describe("control API", () => {
  test("requires the bearer token and refuses browser-shaped requests", async () => {
    dir = tempDir();
    const { daemon: d } = await startDaemon();
    const port = d.state.controlPort;
    const token = d.state.controlToken;
    expect((await raw(port, "/v1/status")).status).toBe(401);
    expect((await raw(port, "/v1/status", { token: "A".repeat(43) })).status).toBe(401);
    expect((await raw(port, "/v1/status", { token })).status).toBe(200);
    const origin = await raw(port, "/v1/status", {
      token,
      headers: { origin: "https://evil.example" },
    });
    expect(origin).toEqual({
      status: 403,
      body: { error: expect.objectContaining({ code: "forbidden" }) },
    });
    const rebinding = await raw(port, "/v1/status", { token, headers: { host: "evil.example" } });
    expect(rebinding.status).toBe(403);
    expect((await raw(port, "/v1/nope", { token })).status).toBe(404);
    expect((await raw(port, "/v1/status", { token, method: "POST" })).status).toBe(405);
    const form = await raw(port, "/v1/pairing", {
      token,
      method: "POST",
      headers: { "content-type": "application/x-www-form-urlencoded" },
      body: "role=owner",
    });
    expect(form.status).toBe(400);
    const extra = await raw(port, "/v1/pairing", {
      token,
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ role: "admin" }),
    });
    expect(extra.status).toBe(400);
  });

  test("pairing: open, long-poll until a device pairs, devices list, rename, revoke", async () => {
    dir = tempDir();
    const { daemon: d, control } = await startDaemon();
    const ticket = await control.openPairing("viewer");
    expect(ticket.uri.startsWith("wrapper://pair?")).toBe(true);
    expect(ticket.addresses).toEqual(["wss://gateway.test"]);
    expect(await control.pairingStatus(ticket.windowId)).toEqual({
      state: "open",
      expiresAt: ticket.expiresAt,
    });
    const waiting = control.waitForPairing(ticket.windowId, { timeoutMs: 5000 });
    const conn = await connectGateway({
      addresses: [`ws://127.0.0.1:${d.gateway.port}`],
      publicKey: ticket.uri.match(/k=([^&]+)/)![1]!,
      pair: { code: ticket.code, device: { name: "Phone", platform: "ios" } },
    });
    const status = await waiting;
    expect(status).toEqual({ state: "paired", deviceId: conn.credentials!.deviceId });

    const [device] = await control.listDevices();
    expect(device).toMatchObject({ name: "Phone", role: "viewer", channels: 1 });
    expect(JSON.stringify(device)).not.toContain("tokenHash");
    expect((await control.status()).devices).toHaveLength(1);

    await control.renameDevice(device!.id, "Kitchen iPad");
    expect((await control.listDevices())[0]!.name).toBe("Kitchen iPad");
    await expect(control.renameDevice(device!.id, "bad\u0000")).rejects.toMatchObject({
      status: 400,
    });

    await control.revokeDevice(device!.id);
    expect((await conn.closed).code).toBe(4012);
    expect(await control.listDevices()).toEqual([]);
    await expect(control.revokeDevice(device!.id)).rejects.toMatchObject({
      status: 404,
      code: "not_found",
    });
  });

  test("pairing wait times out while open; cancel ends it", async () => {
    dir = tempDir();
    const { control } = await startDaemon();
    const ticket = await control.openPairing();
    expect((await control.pairingStatus(ticket.windowId, 50)).state).toBe("open");
    await control.cancelPairing(ticket.windowId);
    expect(await control.pairingStatus(ticket.windowId)).toEqual({ state: "cancelled" });
    await expect(control.cancelPairing(ticket.windowId)).rejects.toBeInstanceOf(
      GatewayControlError,
    );
    await expect(control.pairingStatus("pw_unknown")).rejects.toMatchObject({ status: 404 });
  });

  test("no address means no pairing window", async () => {
    dir = tempDir();
    const { control } = await startDaemon({ hosts: [] });
    await expect(control.openPairing()).rejects.toMatchObject({
      status: 409,
      code: "no_addresses",
    });
  });

  test("tunnel toggle reports unavailability and pushes the tunnel address", async () => {
    dir = tempDir();
    let available = false;
    const { daemon: d, control } = await startDaemon({
      tunnelFactory: async () => (available ? new FakeTunnel() : null),
    });
    await expect(control.setTunnelEnabled(true)).rejects.toMatchObject({
      status: 409,
      code: "unavailable",
    });
    available = true;
    expect(await control.setTunnelEnabled(true)).toMatchObject({
      enabled: true,
      status: "running",
      url: "wss://fake-tunnel.trycloudflare.com",
    });
    await waitFor(() => d.gateway.addresses().includes("wss://fake-tunnel.trycloudflare.com"));
    expect((await control.setTunnelEnabled(false)).enabled).toBe(false);
    await waitFor(() => !d.gateway.addresses().includes("wss://fake-tunnel.trycloudflare.com"));
  });

  test("tunnel toggle without a provider is not_configured", async () => {
    dir = tempDir();
    const { control } = await startDaemon();
    await expect(control.setTunnelEnabled(true)).rejects.toMatchObject({ code: "not_configured" });
  });

  test("stop answers, then shuts the daemon down", async () => {
    dir = tempDir();
    const { daemon: d, control } = await startDaemon();
    await control.stop();
    expect(await d.done).toBe("requested");
    await expect(control.status()).rejects.toMatchObject({ code: "unreachable" });
    daemon = null;
  });
});
