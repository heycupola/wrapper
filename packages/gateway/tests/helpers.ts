import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { WrapperMessage } from "@repo/protocol";
import { connectGateway, type GatewayConnection } from "../src/client/gateway-client";
import { RegistrySessionSource } from "../src/sessions/registry-source";
import { startGateway, type Gateway, type GatewayOptions } from "../src/server/gateway";
import {
  registryRecordFor,
  startFakeSessionHost,
  writeRegistry,
  type FakeSessionHost,
  type FakeSessionHostOptions,
  type RegistryRecord,
} from "../dev/fake-session-host";

export function tempDir(prefix = "wrapper-gw-test-"): string {
  return mkdtempSync(join(tmpdir(), prefix));
}

export async function waitFor<T>(
  fn: () => T | undefined | null | false,
  { timeoutMs = 3000, intervalMs = 10, label = "condition" } = {},
): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = fn();
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${label}`);
    await Bun.sleep(intervalMs);
  }
}

export interface Harness {
  dir: string;
  registryPath: string;
  gateway: Gateway;
  source: RegistrySessionSource;
  hosts: FakeSessionHost[];
  records: RegistryRecord[];
  address: string;
  addHost(
    opts?: FakeSessionHostOptions,
    record?: Partial<RegistryRecord>,
  ): Promise<FakeSessionHost>;
  setRecords(records: RegistryRecord[]): Promise<void>;
  pair(role?: "owner" | "viewer"): Promise<GatewayConnection>;
  auth(credentials: { deviceId: string; token: string }): Promise<GatewayConnection>;
  stop(): Promise<void>;
}

export async function startHarness(overrides: Partial<GatewayOptions> = {}): Promise<Harness> {
  const dir = tempDir();
  const registryPath = join(dir, "sessions.json");
  writeRegistry(registryPath, []);
  const source = new RegistrySessionSource({ path: registryPath, pollIntervalMs: 50 });
  const gateway = await startGateway({
    dataDir: join(dir, "gateway"),
    port: 0,
    bind: "127.0.0.1",
    name: "test-gateway",
    version: "0.0.0-test",
    sessions: source,
    // A loopback bind advertises no LAN address; a configured host lets pairing URIs be
    // built. Tests dial 127.0.0.1 directly.
    hosts: ["wss://gateway.test"],
    interfaces: () => ({}),
    ...overrides,
  });
  const address = `ws://127.0.0.1:${gateway.port}`;
  const hosts: FakeSessionHost[] = [];
  const h: Harness = {
    dir,
    registryPath,
    gateway,
    source,
    hosts,
    records: [],
    address,
    async addHost(opts = {}, record = {}) {
      const host = startFakeSessionHost(opts);
      hosts.push(host);
      await h.setRecords([...h.records, registryRecordFor(host, record)]);
      return host;
    },
    async setRecords(records) {
      h.records = records;
      writeRegistry(registryPath, records);
      source.refresh();
    },
    async pair(role = "owner") {
      const ticket = gateway.openPairing(role);
      return connectGateway({
        addresses: [address],
        publicKey: gateway.identity.publicKey,
        pair: {
          code: ticket.formattedCode.toLowerCase(),
          device: { name: "Test Phone", platform: "ios", app: "1.0.0" },
        },
      });
    },
    auth(credentials) {
      return connectGateway({
        addresses: [address],
        publicKey: gateway.identity.publicKey,
        auth: credentials,
      });
    },
    async stop() {
      await gateway.stop();
      source.close();
      for (const host of hosts) await host.stop();
      rmSync(dir, { recursive: true, force: true });
    },
  };
  return h;
}

/** Collects session frames and lets a test await a specific one. */
export function frameRecorder(conn: GatewayConnection) {
  const frames: WrapperMessage[] = [];
  conn.onFrame((f) => frames.push(f));
  return {
    frames,
    waitFor(predicate: (f: WrapperMessage) => boolean, label = "frame") {
      return waitFor(() => frames.find(predicate), { label });
    },
    output(): string {
      return frames.map((f) => (f.type === "output" ? f.data : "")).join("");
    },
  };
}

/** A raw WebSocket to the channel endpoint, for protocol-violation tests. */
export function rawSocket(address: string): Promise<{
  ws: WebSocket;
  messages: Array<string | ArrayBuffer>;
  closed: Promise<{ code: number; reason: string }>;
}> {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`${address}/v1/channel`);
    ws.binaryType = "arraybuffer";
    const messages: Array<string | ArrayBuffer> = [];
    const closed = new Promise<{ code: number; reason: string }>((r) => {
      ws.onclose = (e) => r({ code: e.code, reason: e.reason });
    });
    ws.onmessage = (e) => messages.push(e.data as string | ArrayBuffer);
    ws.onopen = () => resolve({ ws, messages, closed });
    ws.onerror = () => reject(new Error("raw socket failed"));
  });
}
