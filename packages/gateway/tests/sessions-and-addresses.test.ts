import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { NetworkInterfaceInfo } from "node:os";
import { collectAddresses } from "../src/net/addresses";
import { RegistrySessionSource } from "../src/sessions/registry-source";
import { sessionTitle, type SessionChange } from "../src/sessions/session-source";
import { encodeFrameForDevice } from "../src/server/frames";
import { writeRegistry, type RegistryRecord } from "../dev/fake-session-host";
import { tempDir, waitFor } from "./helpers";

const iface = (address: string, internal = false): NetworkInterfaceInfo => ({
  address,
  netmask: "255.255.255.0",
  family: "IPv4",
  mac: "00:00:00:00:00:00",
  internal,
  cidr: `${address}/24`,
});

describe("addresses", () => {
  test("LAN, then Tailscale, then hosts, then tunnel", () => {
    expect(
      collectAddresses({
        port: 9727,
        interfaces: {
          lo0: [iface("127.0.0.1", true)],
          en0: [iface("192.168.1.20"), { ...iface("fe80::1"), family: "IPv6", scopeid: 0 }],
          utun4: [iface("100.101.102.103")],
          docker0: [iface("172.17.0.1")],
          en5: [iface("8.8.8.8")],
        },
        hosts: ["WSS://My.Host.example/", "not an address"],
        tunnelUrl: "wss://abc-def.trycloudflare.com",
      }),
    ).toEqual([
      "ws://192.168.1.20:9727",
      "ws://100.101.102.103:9727",
      "wss://my.host.example",
      "wss://abc-def.trycloudflare.com",
    ]);
  });

  test("caps at 6 and drops LAN entries first", () => {
    const interfaces = Object.fromEntries(
      Array.from({ length: 8 }, (_, i) => [`en${i}`, [iface(`10.0.0.${i + 1}`)]]),
    );
    const out = collectAddresses({
      port: 1,
      interfaces,
      hosts: ["wss://h.example"],
      tunnelUrl: "wss://t-t.trycloudflare.com",
    });
    expect(out).toHaveLength(6);
    expect(out.slice(-2)).toEqual(["wss://h.example", "wss://t-t.trycloudflare.com"]);
  });

  test("loopback bind advertises no LAN address", () => {
    expect(
      collectAddresses({ port: 1, bind: "127.0.0.1", interfaces: { en0: [iface("10.0.0.1")] } }),
    ).toEqual([]);
  });
});

describe("frames", () => {
  test("small frames pass through; oversized output splits on code point boundaries", () => {
    const sessionId = "ABCDEFGHJKLM";
    expect(encodeFrameForDevice({ type: "output", sessionId, data: "hi" })).toHaveLength(1);
    const data = "🙂".repeat(30_000) + "\u0000".repeat(10_000);
    const parts = encodeFrameForDevice({ type: "output", sessionId, data }, 50_000);
    expect(parts.length).toBeGreaterThan(1);
    const decoded = parts.map((p) => JSON.parse(new TextDecoder().decode(p)).data as string);
    expect(decoded.join("")).toBe(data);
    for (const p of parts) expect(p.length).toBeLessThanOrEqual(50_000);
    for (const d of decoded) expect(d.isWellFormed()).toBe(true);
  });
});

describe("session titles", () => {
  test("label wins, else shell basename", () => {
    expect(sessionTitle({ label: "build", shell: "/bin/zsh" })).toBe("build");
    expect(sessionTitle({ shell: "/opt/homebrew/bin/fish -l" })).toBe("fish");
    expect(sessionTitle({ label: "  ", shell: "" })).toBe("shell");
  });
});

describe("registry session source", () => {
  let dir: string;
  let source: RegistrySessionSource | null = null;
  afterEach(() => {
    source?.close();
    rmSync(dir, { recursive: true, force: true });
  });

  const rec = (id: string, extra: Partial<RegistryRecord> = {}): RegistryRecord => ({
    id,
    pid: process.pid,
    port: 4000,
    cwd: "/tmp",
    shell: "/bin/zsh",
    createdAt: "2026-12-17T00:00:00.000Z",
    shared: true,
    localToken: "t",
    ...extra,
  });

  test("emits added, updated, unshared and ended; exposes only shared, live records", async () => {
    dir = tempDir();
    const path = join(dir, "sessions.json");
    writeRegistry(path, [
      rec("AAAA"),
      rec("BBBB", { shared: false }),
      rec("CCCC", { pid: 999_999 }),
    ]);
    source = new RegistrySessionSource({ path, pollIntervalMs: 10_000 });
    expect(source.list().map((s) => s.id)).toEqual(["AAAA"]);
    const seen: SessionChange[] = [];
    source.subscribe((c) => seen.push(...c));

    writeRegistry(path, [rec("AAAA", { guestInput: true }), rec("BBBB")]);
    await waitFor(() => seen.length >= 2, { label: "watch event" });
    expect(seen.map((c) => c.type).toSorted()).toEqual(["added", "updated"]);
    seen.length = 0;

    writeRegistry(path, [rec("BBBB", { shared: "yes" as unknown as boolean })]);
    source.refresh();
    expect(seen).toEqual([
      { type: "ended", sessionId: "AAAA" },
      { type: "unshared", sessionId: "BBBB" },
    ]);
    seen.length = 0;

    writeRegistry(path, [rec("BBBB", { port: 5000 })]);
    source.refresh();
    expect(seen.map((c) => c.type)).toEqual(["added"]);
  });

  test("a host process that dies is reported as ended by polling", async () => {
    dir = tempDir();
    const path = join(dir, "sessions.json");
    writeRegistry(path, [rec("AAAA")]);
    let alive = true;
    source = new RegistrySessionSource({ path, pollIntervalMs: 20, isPidAlive: () => alive });
    const seen: SessionChange[] = [];
    source.subscribe((c) => seen.push(...c));
    alive = false;
    await waitFor(() => seen.length > 0);
    expect(seen).toEqual([{ type: "ended", sessionId: "AAAA" }]);
  });

  test("malformed files and malformed records fail closed", () => {
    dir = tempDir();
    const path = join(dir, "sessions.json");
    writeFileSync(path, "{", { mode: 0o600 });
    source = new RegistrySessionSource({ path, pollIntervalMs: 10_000 });
    expect(source.list()).toEqual([]);
    writeRegistry(path, [rec("AAAA", { port: 70_000 }), { ...rec("BBBB"), id: "" }, rec("CCCC")]);
    source.refresh();
    expect(source.list().map((s) => s.id)).toEqual(["CCCC"]);
    chmodSync(path, 0o666);
    source.refresh();
    expect(source.list().map((s) => s.id)).toEqual(["CCCC"]);
  });
});
