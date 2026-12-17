/**
 * Constants from the gateway protocol contract (`GATEWAY.md`). Every number
 * here is normative: the Swift client mirrors them, so change the document
 * first.
 */

/** Gateway protocol version carried in `gateway.protocol` (section 4.1). */
export const GATEWAY_PROTOCOL_VERSION = 1 as const;

/** Noise protocol name; exactly 32 bytes, so it is used as the initial `h` unpadded. */
export const GATEWAY_NOISE_PROTOCOL_NAME = "Noise_NK_25519_ChaChaPoly_SHA256";
/** Noise prologue (section 3.1): 17 ASCII bytes. */
export const GATEWAY_PROLOGUE = "wrapper-gateway/1";

export const GATEWAY_DEFAULT_PORT = 9727;
export const GATEWAY_DEFAULT_DEV_PORT = 9728;
export const GATEWAY_CHANNEL_PATH = "/v1/channel";
export const GATEWAY_HEALTH_PATH = "/healthz";
export const GATEWAY_SERVICE_NAME = "wrapper-gateway";

/** Both NK handshake messages are 32 (ephemeral key) + 16 (tag) bytes with an empty payload. */
export const GATEWAY_HANDSHAKE_MESSAGE_BYTES = 48;
export const GATEWAY_HANDSHAKE_TIMEOUT_MS = 10_000;
/** Time allowed between the end of the handshake and a successful `pair`/`auth`. */
export const GATEWAY_OPENING_TIMEOUT_MS = 10_000;

export const GATEWAY_FRAGMENT_FLAG_FINAL = 0x01;
export const GATEWAY_FRAGMENT_RESERVED_MASK = 0xfe;
export const GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES = 32_768;
export const GATEWAY_AEAD_TAG_BYTES = 16;
export const GATEWAY_MAX_FRAGMENT_CIPHERTEXT_BYTES =
  GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES + GATEWAY_AEAD_TAG_BYTES;
/** One WebSocket message after the handshake: flags byte plus ciphertext. */
export const GATEWAY_MAX_FRAGMENT_WIRE_BYTES = 1 + GATEWAY_MAX_FRAGMENT_CIPHERTEXT_BYTES;
/** Equal to `MAX_WIRE_FRAME_BYTES` in `codec.ts`. */
export const GATEWAY_MAX_LOGICAL_MESSAGE_BYTES = 131_072;

/** Idle interval after which a peer may send `ping`. */
export const GATEWAY_PING_INTERVAL_MS = 25_000;

export const GATEWAY_CLOSE_CODES = {
  shuttingDown: 1001,
  sessionEnded: 4001,
  protocolError: 4002,
  unauthorized: 4003,
  timeout: 4008,
  sessionUnshared: 4011,
  deviceRevoked: 4012,
} as const;
export type GatewayCloseCode = (typeof GATEWAY_CLOSE_CODES)[keyof typeof GATEWAY_CLOSE_CODES];

export const GATEWAY_ERROR_CODES = [
  "bad_request",
  "invalid_code",
  "expired_code",
  "unknown_device",
  "revoked",
  "rate_limited",
  "not_found",
  "forbidden",
] as const;
export type GatewayErrorCode = (typeof GATEWAY_ERROR_CODES)[number];

export const GATEWAY_ROLES = ["owner", "viewer"] as const;
export type GatewayRole = (typeof GATEWAY_ROLES)[number];

export const GATEWAY_ACCESS = ["rw", "view"] as const;
export type GatewayAccess = (typeof GATEWAY_ACCESS)[number];

/** Crockford-style alphabet without I, L, O, U (section 6). 32 symbols, 5 bits each. */
export const PAIRING_CODE_ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
export const PAIRING_CODE_LENGTH = 8;
export const PAIRING_WINDOW_TTL_MS = 5 * 60_000;
export const PAIRING_MAX_WRONG_CODES = 5;
export const PAIRING_MAX_ATTEMPTS_PER_MINUTE = 10;
export const PAIRING_URI_PREFIX = "wrapper://pair";
export const PAIRING_URI_VERSION = 1 as const;
/** Upper bound on a pairing URI so it always fits a scannable QR code. */
export const PAIRING_URI_MAX_LENGTH = 2048;

export const AUTH_MAX_FAILURES_PER_MINUTE = 10;
/** Channels that have not finished opening (handshake + `pair`/`auth`) at once. */
export const GATEWAY_MAX_PENDING_CHANNELS = 32;

/** Applies to the pairing URI `a` params and to every `addresses` list on the wire. */
export const GATEWAY_MAX_ADDRESSES = 6;
export const GATEWAY_MAX_ADDRESS_LENGTH = 255;
export const GATEWAY_NAME_MAX_LENGTH = 64;
export const DEVICE_NAME_MAX_LENGTH = 64;

/** The gateway exits this long after the last shared session, pairing window and device are gone. */
export const GATEWAY_IDLE_EXIT_MS = 60_000;
