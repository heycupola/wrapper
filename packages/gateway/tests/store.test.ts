import { afterEach, describe, expect, test } from "bun:test";
import {
  chmodSync,
  existsSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { DeviceStore, LAST_SEEN_PERSIST_INTERVAL_MS, hashDeviceToken } from "../src/store/devices";
import { IdentityError, loadOrCreateIdentity, sanitizeGatewayName } from "../src/store/identity";
import { tempDir } from "./helpers";

let dir: string;
afterEach(() => rmSync(dir, { recursive: true, force: true }));

function clock(start = 1_700_000_000_000) {
  return {
    t: start,
    now() {
      return this.t;
    },
  };
}

const mode = (path: string) => statSync(path).mode & 0o777;

describe("identity", () => {
  test("created once with 0600 in a 0700 dir and reloaded unchanged", () => {
    dir = join(tempDir(), "gateway");
    const a = loadOrCreateIdentity(dir, { name: "box" });
    expect(a.gatewayId).toMatch(/^gw_[A-Za-z0-9_-]{12}$/);
    expect(a.publicKey).toHaveLength(43);
    expect(mode(dir)).toBe(0o700);
    expect(mode(join(dir, "identity.json"))).toBe(0o600);
    const b = loadOrCreateIdentity(dir, { name: "renamed" });
    expect(b.publicKey).toBe(a.publicKey);
    expect(b.gatewayId).toBe(a.gatewayId);
    expect(b.name).toBe("renamed");
  });

  test("a corrupt identity is never replaced", () => {
    dir = tempDir();
    writeFileSync(join(dir, "identity.json"), "{oops", { mode: 0o600 });
    expect(() => loadOrCreateIdentity(dir, { name: "box" })).toThrow(IdentityError);
    expect(readFileSync(join(dir, "identity.json"), "utf8")).toBe("{oops");
  });

  test("a mismatched key pair is refused", () => {
    dir = tempDir();
    const a = loadOrCreateIdentity(dir, { name: "box" });
    const path = join(dir, "identity.json");
    const json = JSON.parse(readFileSync(path, "utf8"));
    json.publicKey = a.publicKey.replace(/^./, a.publicKey[0] === "A" ? "B" : "A");
    writeFileSync(path, JSON.stringify(json), { mode: 0o600 });
    expect(() => loadOrCreateIdentity(dir, { name: "box" })).toThrow("does not match");
  });

  test("loose permissions are tightened", () => {
    dir = tempDir();
    loadOrCreateIdentity(dir, { name: "box" });
    chmodSync(join(dir, "identity.json"), 0o644);
    loadOrCreateIdentity(dir, { name: "box" });
    expect(mode(join(dir, "identity.json"))).toBe(0o600);
  });

  test("hostnames are sanitised into valid names", () => {
    expect(sanitizeGatewayName("cans-macbook.local")).toBe("cans-macbook.local");
    expect(sanitizeGatewayName("\u001b[31mred")).toBe("[31mred");
    expect(sanitizeGatewayName("")).toBe("wrapper");
    expect([...sanitizeGatewayName("x".repeat(100))].length).toBe(64);
  });
});

describe("device store", () => {
  test("stores only token hashes and verifies in both directions", () => {
    dir = tempDir();
    const store = new DeviceStore(dir);
    const { device, token } = store.create({ name: "Phone", platform: "ios", role: "owner" });
    const text = readFileSync(join(dir, "devices.json"), "utf8");
    expect(text).not.toContain(token);
    expect(text).toContain(hashDeviceToken(token));
    expect(mode(join(dir, "devices.json"))).toBe(0o600);
    expect(store.verify(device.id, token)?.id).toBe(device.id);
    expect(store.verify(device.id, `${token.slice(0, 42)}A`)).toBeNull();
    expect(store.verify("dev_AAAAAAAAAAAA", token)).toBeNull();
    expect(new DeviceStore(dir).verify(device.id, token)?.role).toBe("owner");
    expect(JSON.stringify(store.list())).not.toContain("tokenHash");
  });

  test("rename, revoke and validation", () => {
    dir = tempDir();
    const store = new DeviceStore(dir);
    const { device, token } = store.create({ name: "Phone", platform: "ios", role: "viewer" });
    expect(store.rename(device.id, "Tablet")).toBe(true);
    expect(() => store.rename(device.id, "bad\u0007")).toThrow();
    expect(new DeviceStore(dir).get(device.id)?.name).toBe("Tablet");
    expect(store.revoke(device.id)).toBe(hashDeviceToken(token));
    expect(store.revoke(device.id)).toBeNull();
    expect(new DeviceStore(dir).list()).toEqual([]);
  });

  test("lastSeenAt is throttled on disk but current in memory", () => {
    dir = tempDir();
    const c = clock();
    const store = new DeviceStore(dir, { clock: c });
    const { device } = store.create({ name: "Phone", platform: "ios", role: "owner" });
    const onDisk = () =>
      JSON.parse(readFileSync(join(dir, "devices.json"), "utf8")).devices[0].lastSeenAt;
    const first = onDisk();
    c.t += 60_000;
    store.touch(device.id);
    expect(onDisk()).toBe(first);
    expect(store.get(device.id)?.lastSeenAt).toBe(new Date(c.t).toISOString());
    c.t += LAST_SEEN_PERSIST_INTERVAL_MS;
    store.touch(device.id);
    expect(onDisk()).toBe(new Date(c.t).toISOString());
    c.t += 1000;
    store.touch(device.id);
    store.flush();
    expect(onDisk()).toBe(new Date(c.t).toISOString());
  });

  test("tolerant reads: invalid records skipped, corrupt file moved aside before rewrite", () => {
    dir = tempDir();
    const store = new DeviceStore(dir);
    const { device, token } = store.create({ name: "Phone", platform: "ios", role: "owner" });
    const path = join(dir, "devices.json");
    const json = JSON.parse(readFileSync(path, "utf8"));
    json.devices.push({ id: "garbage" }, { ...json.devices[0], name: "\u001b" });
    writeFileSync(path, JSON.stringify(json), { mode: 0o600 });
    expect(new DeviceStore(dir).list().map((d) => d.id)).toEqual([device.id]);

    writeFileSync(path, "not json", { mode: 0o600 });
    const broken = new DeviceStore(dir);
    expect(broken.verify(device.id, token)).toBeNull();
    broken.create({ name: "New", platform: "cli", role: "owner" });
    expect(readdirSync(dir).some((f) => f.startsWith("devices.json.corrupt-"))).toBe(true);
    expect(existsSync(path)).toBe(true);
  });
});
