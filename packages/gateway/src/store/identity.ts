import { join } from "node:path";
import {
  GATEWAY_NAME_MAX_LENGTH,
  decodeBase64Url,
  encodeBase64Url,
  isValidDisplayName,
} from "@repo/protocol";
import { z } from "zod";
import {
  generateKeyPair,
  keyPairFromPrivate,
  randomBytes,
  type KeyPair,
} from "../crypto/primitives";
import { systemClock, type Clock } from "../util/runtime";
import { createFileExclusive, readSecureFile, writeFileAtomic } from "./secure-files";

export const IDENTITY_FILE = "identity.json";

const IdentityFileSchema = z.object({
  version: z.literal(1),
  gatewayId: z.string().regex(/^gw_[A-Za-z0-9_-]{12}$/),
  name: z.string(),
  privateKey: z.string().length(43),
  publicKey: z.string().length(43),
  createdAt: z.string(),
});

export interface GatewayIdentity {
  gatewayId: string;
  name: string;
  keyPair: KeyPair;
  /** base64url, as it appears in the pairing URI `k`. */
  publicKey: string;
  createdAt: string;
}

export class IdentityError extends Error {
  override name = "IdentityError";
}

// oxlint-disable-next-line no-control-regex
const NAME_FORBIDDEN = /[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/gu;

/** Short hostname-derived names can carry characters the name rules refuse. */
export function sanitizeGatewayName(name: string): string {
  const cleaned = name.replace(NAME_FORBIDDEN, "").trim();
  const clipped = [...cleaned].slice(0, GATEWAY_NAME_MAX_LENGTH).join("");
  return isValidDisplayName(clipped, GATEWAY_NAME_MAX_LENGTH) ? clipped : "wrapper";
}

/**
 * Load `<dir>/identity.json`, creating it on first start.
 *
 * Fails closed: an unreadable or invalid identity file throws instead of
 * being replaced, because a silently rotated key would make every paired
 * device reject the gateway (and teach users to click through key changes).
 * The display name is not secret and follows `name` when it changes.
 */
export function loadOrCreateIdentity(
  dir: string,
  opts: { name: string; clock?: Clock },
): GatewayIdentity {
  const path = join(dir, IDENTITY_FILE);
  const name = sanitizeGatewayName(opts.name);
  const read = readSecureFile(path);
  if (read.kind === "error") throw new IdentityError(`cannot read ${path}: ${read.error.message}`);
  if (read.kind === "missing") {
    const keyPair = generateKeyPair();
    const record = {
      version: 1 as const,
      gatewayId: `gw_${encodeBase64Url(randomBytes(9))}`,
      name,
      privateKey: encodeBase64Url(keyPair.privateKey),
      publicKey: encodeBase64Url(keyPair.publicKey),
      createdAt: new Date((opts.clock ?? systemClock).now()).toISOString(),
    };
    if (!createFileExclusive(path, `${JSON.stringify(record, null, 2)}\n`)) {
      // Another process created it first; use theirs.
      return loadOrCreateIdentity(dir, opts);
    }
    return toIdentity(record, keyPair);
  }

  let json: unknown;
  try {
    json = JSON.parse(read.text);
  } catch {
    throw new IdentityError(`${path} is not valid JSON; refusing to replace the gateway key`);
  }
  const parsed = IdentityFileSchema.safeParse(json);
  if (!parsed.success)
    throw new IdentityError(`${path} is invalid; refusing to replace the gateway key`);
  const privateKey = decodeBase64Url(parsed.data.privateKey);
  if (!privateKey || privateKey.length !== 32)
    throw new IdentityError(`${path} has an invalid key`);
  const keyPair = keyPairFromPrivate(privateKey);
  if (encodeBase64Url(keyPair.publicKey) !== parsed.data.publicKey) {
    throw new IdentityError(`${path} public key does not match its private key`);
  }
  const record = parsed.data;
  if (record.name !== name) {
    record.name = name;
    writeFileAtomic(path, `${JSON.stringify(record, null, 2)}\n`);
  }
  return toIdentity(record, keyPair);
}

function toIdentity(record: z.infer<typeof IdentityFileSchema>, keyPair: KeyPair): GatewayIdentity {
  return {
    gatewayId: record.gatewayId,
    name: record.name,
    keyPair,
    publicKey: record.publicKey,
    createdAt: record.createdAt,
  };
}
