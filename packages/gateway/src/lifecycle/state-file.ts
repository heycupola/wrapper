import { join } from "node:path";
import { z } from "zod";
import {
  createFileExclusive,
  readSecureFile,
  safeUnlink,
  writeFileAtomic,
} from "../store/secure-files";
import { isPidAlive } from "../util/runtime";

export const GATEWAY_STATE_FILE = "gateway.json";
/** Held for the life of the daemon so two starts cannot both run. */
export const GATEWAY_LOCK_FILE = "gateway.lock";

/**
 * `<state>/gateway.json` (GATEWAY.md section 10, extended by section 12).
 * Mode 0600: `controlToken` grants full control of the gateway.
 */
export const GatewayStateFileSchema = z.object({
  pid: z.number().int().positive(),
  port: z.number().int().min(1).max(65_535),
  startedAt: z.string(),
  version: z.string().max(64),
  controlPort: z.number().int().min(1).max(65_535),
  controlToken: z.string().regex(/^[A-Za-z0-9_-]{43}$/),
});
export type GatewayStateFile = z.infer<typeof GatewayStateFileSchema>;

export function gatewayStatePath(stateDir: string): string {
  return join(stateDir, GATEWAY_STATE_FILE);
}

/** The state file if it is present and well formed; null otherwise (never throws). */
export function readGatewayState(stateDir: string): GatewayStateFile | null {
  const read = readSecureFile(gatewayStatePath(stateDir));
  if (read.kind !== "ok") return null;
  try {
    const parsed = GatewayStateFileSchema.safeParse(JSON.parse(read.text));
    return parsed.success ? parsed.data : null;
  } catch {
    return null;
  }
}

export function writeGatewayState(stateDir: string, state: GatewayStateFile): void {
  writeFileAtomic(gatewayStatePath(stateDir), `${JSON.stringify(state, null, 2)}\n`);
}

/** Removes the state file only if it still belongs to `pid`. */
export function removeGatewayState(stateDir: string, pid: number): void {
  if (readGatewayState(stateDir)?.pid === pid) safeUnlink(gatewayStatePath(stateDir));
}

export class GatewayAlreadyRunningError extends Error {
  override name = "GatewayAlreadyRunningError";
  constructor(readonly pid: number) {
    super(`a gateway is already running (pid ${pid})`);
  }
}

/**
 * Take the daemon lock: an exclusively created file holding our pid. A lock
 * whose pid is dead (or that cannot be read) is stale and taken over. As a
 * backstop for the small window where two starters both clear a stale lock,
 * the fixed public port makes the second listener fail.
 */
export function acquireGatewayLock(stateDir: string, pid = process.pid): () => void {
  const path = join(stateDir, GATEWAY_LOCK_FILE);
  const contents = `${JSON.stringify({ pid })}\n`;
  for (let attempt = 0; attempt < 2; attempt++) {
    if (createFileExclusive(path, contents)) {
      return () => {
        if (lockOwner(path) === pid) safeUnlink(path);
      };
    }
    const owner = lockOwner(path);
    if (owner !== null && isPidAlive(owner)) throw new GatewayAlreadyRunningError(owner);
    safeUnlink(path);
  }
  throw new Error("could not take the gateway lock");
}

function lockOwner(path: string): number | null {
  const read = readSecureFile(path);
  if (read.kind !== "ok") return null;
  try {
    const pid = (JSON.parse(read.text) as { pid?: unknown }).pid;
    return typeof pid === "number" && Number.isInteger(pid) && pid > 0 ? pid : null;
  } catch {
    return null;
  }
}
