import { renameSync } from "node:fs";
import { join } from "node:path";
import {
  DEVICE_NAME_MAX_LENGTH,
  DEVICE_TOKEN_PATTERN,
  DeviceIdSchema,
  DeviceNameSchema,
  DevicePlatformSchema,
  GatewayRoleSchema,
  decodeHex,
  encodeBase64Url,
  encodeHex,
  isValidDisplayName,
  type GatewayRole,
} from "@repo/protocol";
import { z } from "zod";
import { constantTimeEqual, randomBytes, sha256 } from "../crypto/primitives";
import {
  errorMessage,
  silentLogger,
  systemClock,
  type Clock,
  type GatewayLogger,
} from "../util/runtime";
import { readSecureFile, writeFileAtomic } from "./secure-files";

export const DEVICES_FILE = "devices.json";
/** Upper bound on paired devices so the file and the scan stay small. */
export const MAX_DEVICES = 100;
/** `lastSeenAt` is persisted at most this often per device; memory is always current. */
export const LAST_SEEN_PERSIST_INTERVAL_MS = 10 * 60_000;

const DeviceRecordSchema = z.object({
  id: DeviceIdSchema,
  name: DeviceNameSchema,
  platform: DevicePlatformSchema,
  role: GatewayRoleSchema,
  tokenHash: z.string().regex(/^[0-9a-f]{64}$/),
  createdAt: z.string(),
  lastSeenAt: z.string().nullable(),
});
export type DeviceRecord = z.infer<typeof DeviceRecordSchema>;
/** What leaves the store: never the token hash. */
export type DeviceSummary = Omit<DeviceRecord, "tokenHash">;

/**
 * SHA-256 (hex) of the token's ASCII form. Only the hash is stored, so a
 * leaked devices.json does not grant access.
 */
export function hashDeviceToken(token: string): string {
  return encodeHex(sha256(new TextEncoder().encode(token)));
}

function summarize(d: DeviceRecord): DeviceSummary {
  return {
    id: d.id,
    name: d.name,
    platform: d.platform,
    role: d.role,
    createdAt: d.createdAt,
    lastSeenAt: d.lastSeenAt,
  };
}

/** Compared against when the device id is unknown, so both failure paths cost the same. */
const DUMMY_HASH = new Uint8Array(32);

export interface DeviceStoreOptions {
  clock?: Clock;
  logger?: GatewayLogger;
}

/**
 * `<dir>/devices.json`. The gateway process is the only writer; the CLI goes
 * through the control API. Reads are tolerant (invalid records are skipped,
 * an unreadable file counts as empty and is moved aside before the next
 * write) because an empty list fails closed: nobody gets in.
 */
export class DeviceStore {
  readonly #path: string;
  readonly #clock: Clock;
  readonly #log: GatewayLogger;
  #devices: DeviceRecord[] = [];
  readonly #persistedLastSeen = new Map<string, number>();
  #corrupt = false;

  constructor(dir: string, opts: DeviceStoreOptions = {}) {
    this.#path = join(dir, DEVICES_FILE);
    this.#clock = opts.clock ?? systemClock;
    this.#log = opts.logger ?? silentLogger;
    this.#load();
  }

  #load(): void {
    const read = readSecureFile(this.#path);
    if (read.kind === "missing") return;
    if (read.kind === "error") {
      this.#log.warn("devices file unreadable; treating as empty", { error: read.error.message });
      this.#corrupt = true;
      return;
    }
    let json: unknown;
    try {
      json = JSON.parse(read.text);
    } catch {
      this.#log.warn("devices file is not JSON; treating as empty");
      this.#corrupt = true;
      return;
    }
    const list = (json as { devices?: unknown } | null)?.devices;
    if (!Array.isArray(list)) {
      this.#corrupt = true;
      return;
    }
    const seen = new Set<string>();
    for (const item of list.slice(0, MAX_DEVICES)) {
      const parsed = DeviceRecordSchema.safeParse(item);
      if (!parsed.success || seen.has(parsed.data.id)) {
        this.#log.warn("skipping invalid device record");
        continue;
      }
      seen.add(parsed.data.id);
      this.#devices.push(parsed.data);
      if (parsed.data.lastSeenAt) {
        this.#persistedLastSeen.set(parsed.data.id, Date.parse(parsed.data.lastSeenAt));
      }
    }
  }

  #save(): void {
    if (this.#corrupt) {
      try {
        renameSync(this.#path, `${this.#path}.corrupt-${this.#clock.now()}`);
      } catch (err) {
        this.#log.warn("could not move corrupt devices file aside", { error: errorMessage(err) });
      }
      this.#corrupt = false;
    }
    const body = { version: 1, devices: this.#devices };
    writeFileAtomic(this.#path, `${JSON.stringify(body, null, 2)}\n`);
    for (const d of this.#devices) {
      if (d.lastSeenAt) this.#persistedLastSeen.set(d.id, Date.parse(d.lastSeenAt));
    }
  }

  list(): DeviceSummary[] {
    return this.#devices.map(summarize);
  }

  get(id: string): DeviceSummary | null {
    const d = this.#devices.find((x) => x.id === id);
    return d ? summarize(d) : null;
  }

  get size(): number {
    return this.#devices.length;
  }

  /** Create a device and return its token. The token exists only in the return value. */
  create(input: { name: string; platform: string; role: GatewayRole }): {
    device: DeviceSummary;
    token: string;
  } {
    if (this.#devices.length >= MAX_DEVICES) throw new Error("too many paired devices");
    if (!isValidDisplayName(input.name, DEVICE_NAME_MAX_LENGTH)) throw new Error("invalid name");
    let id: string;
    do {
      id = `dev_${encodeBase64Url(randomBytes(9))}`;
    } while (this.#devices.some((d) => d.id === id));
    const token = encodeBase64Url(randomBytes(32));
    const now = new Date(this.#clock.now()).toISOString();
    const record: DeviceRecord = {
      id,
      name: input.name,
      platform: input.platform,
      role: input.role,
      tokenHash: hashDeviceToken(token),
      createdAt: now,
      lastSeenAt: now,
    };
    this.#devices.push(record);
    this.#save();
    return { device: summarize(record), token };
  }

  /**
   * Check a credential in constant time with respect to the token. Unknown id
   * and wrong token both return null and do the same hashing work.
   */
  verify(deviceId: string, token: string): DeviceSummary | null {
    const record = this.#devices.find((d) => d.id === deviceId);
    const presented = sha256(new TextEncoder().encode(token));
    const expected = record ? decodeHex(record.tokenHash)! : DUMMY_HASH;
    const ok = constantTimeEqual(presented, expected) && DEVICE_TOKEN_PATTERN.test(token);
    if (!record || !ok) return null;
    return summarize(record);
  }

  /** Record a connection. Persists only when the stored value is stale enough. */
  touch(deviceId: string): void {
    const record = this.#devices.find((d) => d.id === deviceId);
    if (!record) return;
    const now = this.#clock.now();
    record.lastSeenAt = new Date(now).toISOString();
    const persisted = this.#persistedLastSeen.get(deviceId) ?? 0;
    if (now - persisted >= LAST_SEEN_PERSIST_INTERVAL_MS) this.#save();
  }

  /** Persist any in-memory `lastSeenAt` updates (called on shutdown). */
  flush(): void {
    const dirty = this.#devices.some(
      (d) => d.lastSeenAt && Date.parse(d.lastSeenAt) !== this.#persistedLastSeen.get(d.id),
    );
    if (dirty) this.#save();
  }

  /** Remove a device. Returns its token hash (for revocation bookkeeping), or null if unknown. */
  revoke(id: string): string | null {
    const record = this.#devices.find((d) => d.id === id);
    if (!record) return null;
    this.#devices = this.#devices.filter((d) => d.id !== id);
    this.#persistedLastSeen.delete(id);
    this.#save();
    return record.tokenHash;
  }

  rename(id: string, name: string): boolean {
    if (!isValidDisplayName(name, DEVICE_NAME_MAX_LENGTH)) throw new Error("invalid name");
    const record = this.#devices.find((d) => d.id === id);
    if (!record) return false;
    record.name = name;
    this.#save();
    return true;
  }
}
