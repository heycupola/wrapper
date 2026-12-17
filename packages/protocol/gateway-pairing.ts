import { normalizeGatewayAddress } from "./gateway-address";
import {
  GATEWAY_MAX_ADDRESSES,
  GATEWAY_NAME_MAX_LENGTH,
  PAIRING_CODE_ALPHABET,
  PAIRING_CODE_LENGTH,
  PAIRING_URI_MAX_LENGTH,
  PAIRING_URI_PREFIX,
  PAIRING_URI_VERSION,
} from "./gateway-constants";
import { decodeBase64Url, isValidDisplayName } from "./gateway-encoding";

const PAIRING_CODE_PATTERN = new RegExp(`^[${PAIRING_CODE_ALPHABET}]{${PAIRING_CODE_LENGTH}}$`);

/**
 * A fresh pairing code: 8 symbols from a 32-symbol alphabet (40 bits). A byte
 * masked to 5 bits is uniform because 256 is a multiple of 32, so no
 * rejection sampling is needed.
 */
export function generatePairingCode(random: (n: number) => Uint8Array = randomBytes): string {
  const bytes = random(PAIRING_CODE_LENGTH);
  let code = "";
  for (let i = 0; i < PAIRING_CODE_LENGTH; i++) code += PAIRING_CODE_ALPHABET[bytes[i]! & 31];
  return code;
}

/**
 * Canonical 8-character form of user-typed input, or null. Matching ignores
 * case, dashes and spaces (section 6); nothing else is forgiven.
 */
export function normalizePairingCode(input: string): string | null {
  if (typeof input !== "string" || input.length > 32) return null;
  const code = input.replace(/[\s-]/g, "").toUpperCase();
  return PAIRING_CODE_PATTERN.test(code) ? code : null;
}

/** `XXXX-XXXX` for display. Returns the input unchanged when it is not a valid code. */
export function formatPairingCode(code: string): string {
  const normalized = normalizePairingCode(code);
  if (!normalized) return code;
  return `${normalized.slice(0, 4)}-${normalized.slice(4)}`;
}

export interface PairingUri {
  version: typeof PAIRING_URI_VERSION;
  /** Gateway static X25519 public key, base64url (43 chars). */
  publicKey: string;
  /** Canonical 8-character code. */
  code: string;
  name: string;
  /** Canonical addresses in preference order, 1 to 6. */
  addresses: string[];
}

export function isValidGatewayPublicKey(key: string): boolean {
  if (typeof key !== "string" || key.length !== 43) return false;
  const bytes = decodeBase64Url(key);
  return bytes !== null && bytes.length === 32;
}

/**
 * Encode a pairing URI. Throws on invalid input: this runs on the gateway
 * with its own data, so bad input is a programming error, not a peer error.
 */
export function encodePairingUri(uri: Omit<PairingUri, "version">): string {
  if (!isValidGatewayPublicKey(uri.publicKey)) throw new Error("invalid gateway public key");
  const code = normalizePairingCode(uri.code);
  if (!code) throw new Error("invalid pairing code");
  if (!isValidDisplayName(uri.name, GATEWAY_NAME_MAX_LENGTH)) throw new Error("invalid name");
  if (uri.addresses.length === 0 || uri.addresses.length > GATEWAY_MAX_ADDRESSES) {
    throw new Error("pairing URI needs 1 to 6 addresses");
  }
  const addresses = uri.addresses.map((address) => {
    const normalized = normalizeGatewayAddress(address);
    if (!normalized) throw new Error("invalid address");
    return normalized;
  });
  const params = [
    `v=${PAIRING_URI_VERSION}`,
    `k=${uri.publicKey}`,
    `c=${code}`,
    `n=${encodeURIComponent(uri.name)}`,
    ...addresses.map((address) => `a=${encodeURIComponent(address)}`),
  ];
  const text = `${PAIRING_URI_PREFIX}?${params.join("&")}`;
  if (text.length > PAIRING_URI_MAX_LENGTH) throw new Error("pairing URI too long");
  return text;
}

/**
 * Parse a scanned or pasted pairing URI. Returns null on anything that is not
 * exactly a v1 pairing URI.
 *
 * The query is split by hand instead of with `URLSearchParams` because that
 * decodes `+` as a space while Swift's `URLComponents` does not; here `+` is
 * always a literal plus so both implementations agree. Unknown parameters are
 * ignored for forward compatibility; repeated single-valued parameters are
 * rejected because there is no safe way to pick one.
 */
export function parsePairingUri(input: string): PairingUri | null {
  if (typeof input !== "string" || input.length > PAIRING_URI_MAX_LENGTH) return null;
  const text = input.trim();
  const prefix = `${PAIRING_URI_PREFIX}?`;
  if (text.slice(0, prefix.length).toLowerCase() !== prefix) return null;
  const query = text.slice(prefix.length);
  if (query.includes("#")) return null;

  const single = new Map<string, string>();
  const addresses: string[] = [];
  for (const part of query.split("&")) {
    const eq = part.indexOf("=");
    if (eq <= 0) return null;
    const key = part.slice(0, eq);
    let value: string;
    try {
      value = decodeURIComponent(part.slice(eq + 1));
    } catch {
      return null;
    }
    if (key === "a") {
      addresses.push(value);
    } else if (key === "v" || key === "k" || key === "c" || key === "n") {
      if (single.has(key)) return null;
      single.set(key, value);
    }
  }

  if (single.get("v") !== String(PAIRING_URI_VERSION)) return null;
  const publicKey = single.get("k");
  if (publicKey === undefined || !isValidGatewayPublicKey(publicKey)) return null;
  const rawCode = single.get("c");
  if (rawCode === undefined || !PAIRING_CODE_PATTERN.test(rawCode)) return null;
  const name = single.get("n");
  if (name === undefined || !isValidDisplayName(name, GATEWAY_NAME_MAX_LENGTH)) return null;
  if (addresses.length === 0 || addresses.length > GATEWAY_MAX_ADDRESSES) return null;
  const normalized: string[] = [];
  for (const address of addresses) {
    const value = normalizeGatewayAddress(address);
    if (!value) return null;
    if (!normalized.includes(value)) normalized.push(value);
  }
  return { version: PAIRING_URI_VERSION, publicKey, code: rawCode, name, addresses: normalized };
}

function randomBytes(n: number): Uint8Array {
  const bytes = new Uint8Array(n);
  crypto.getRandomValues(bytes);
  return bytes;
}
