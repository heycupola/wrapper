/**
 * Builds `packages/protocol/fixtures/gateway-v1.json` (GATEWAY.md section 11).
 *
 * Everything is deterministic: fixed keys, fixed ephemerals, fixed tokens.
 * `tests/fixtures.test.ts` rebuilds the object and fails when the committed
 * file differs, so edit this module and run `bun run fixtures`, never the
 * JSON by hand. The structure is consumed by the Swift client; only add.
 */
import {
  GATEWAY_CLOSE_CODES,
  GATEWAY_DEFAULT_DEV_PORT,
  GATEWAY_DEFAULT_PORT,
  GATEWAY_ERROR_CODES,
  GATEWAY_FRAGMENT_FLAG_FINAL,
  GATEWAY_HANDSHAKE_MESSAGE_BYTES,
  GATEWAY_MAX_ADDRESSES,
  GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES,
  GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  GATEWAY_NOISE_PROTOCOL_NAME,
  GATEWAY_PROLOGUE,
  GATEWAY_PROTOCOL_VERSION,
  PAIRING_CODE_ALPHABET,
  PAIRING_CODE_LENGTH,
  PAIRING_MAX_ATTEMPTS_PER_MINUTE,
  PAIRING_MAX_WRONG_CODES,
  PAIRING_WINDOW_TTL_MS,
  AUTH_MAX_FAILURES_PER_MINUTE,
  GATEWAY_MAX_PENDING_CHANNELS,
  classifyDeviceMessage,
  classifyGatewayMessage,
  classifyGatewayAddress,
  encodeBase64Url,
  encodeHex,
  encodePairingUri,
  normalizeGatewayAddress,
  normalizePairingCode,
  parsePairingUri,
  formatPairingCode,
} from "@repo/protocol";
import { NoiseNKInitiator, NoiseNKResponder, type NoiseTransport } from "../src/crypto/noise";
import { keyPairFromPrivate, sha256 } from "../src/crypto/primitives";
import { encryptLogicalMessage } from "../src/channel/framing";
import publishedVectors from "../tests/vectors/noise-nk-25519-chachapoly-sha256.json";

const utf8 = new TextEncoder();
const hex = encodeHex;
const derive = (label: string): Uint8Array =>
  sha256(utf8.encode(`wrapper-gateway-fixture/${label}`));

const PROLOGUE = utf8.encode(GATEWAY_PROLOGUE);
const SESSION_ID = "4J8K2PQ7XYZA";
const DEVICE_ID = "dev_3fK9pQ2xLmA1";
const DEVICE_TOKEN = encodeBase64Url(derive("device-token"));
const GATEWAY_INFO = {
  id: "gw_Qm9yZWFsaXNt",
  name: "cans-macbook",
  version: "0.3.0",
  protocol: GATEWAY_PROTOCOL_VERSION,
};
const ADDRESSES = ["ws://192.168.1.20:9727", "wss://example.trycloudflare.com"];

interface HandshakeKeys {
  responderStaticPrivate: Uint8Array;
  initiatorEphemeralPrivate: Uint8Array;
  responderEphemeralPrivate: Uint8Array;
}

const PRIMARY_KEYS: HandshakeKeys = {
  responderStaticPrivate: derive("responder-static"),
  initiatorEphemeralPrivate: derive("initiator-ephemeral"),
  responderEphemeralPrivate: derive("responder-ephemeral"),
};

function handshake(keys: HandshakeKeys) {
  const s = keyPairFromPrivate(keys.responderStaticPrivate);
  const initiator = new NoiseNKInitiator({
    remoteStaticPublicKey: s.publicKey,
    prologue: PROLOGUE,
    ephemeralPrivateKey: Uint8Array.from(keys.initiatorEphemeralPrivate),
  });
  const responder = new NoiseNKResponder({
    staticKeyPair: s,
    prologue: PROLOGUE,
    ephemeralPrivateKey: Uint8Array.from(keys.responderEphemeralPrivate),
  });
  const message1 = initiator.writeMessage1();
  responder.readMessage1(message1);
  const { message: message2, transport: gateway } = responder.writeMessage2();
  const { transport: device } = initiator.readMessage2(message2);
  return { s, message1, message2, device, gateway };
}

type Direction = "device-to-gateway" | "gateway-to-device";

function senderFor(h: { device: NoiseTransport; gateway: NoiseTransport }, direction: Direction) {
  return direction === "device-to-gateway" ? h.device.send : h.gateway.send;
}

function fragmentRecords(fragments: Uint8Array[], plaintext: Uint8Array) {
  return fragments.map((wire, i) => {
    const start = i * GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES;
    const end = Math.min(start + GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES, plaintext.length);
    return {
      flags: hex(wire.subarray(0, 1)),
      plaintextLength: end - start,
      wire: hex(wire),
    };
  });
}

function buildHandshakeFixture() {
  const h = handshake(PRIMARY_KEYS);
  const pubE = (k: Uint8Array) => hex(keyPairFromPrivate(k).publicKey);
  const transcript: Array<[Direction, string]> = [
    ["device-to-gateway", JSON.stringify({ t: "auth", deviceId: DEVICE_ID, token: DEVICE_TOKEN })],
    [
      "gateway-to-device",
      JSON.stringify({ t: "ready", role: "owner", gateway: GATEWAY_INFO, addresses: ADDRESSES }),
    ],
    ["device-to-gateway", JSON.stringify({ t: "session.open", id: 2, sessionId: SESSION_ID })],
    [
      "gateway-to-device",
      JSON.stringify({ t: "session.ready", id: 2, sessionId: SESSION_ID, access: "rw" }),
    ],
    [
      "gateway-to-device",
      JSON.stringify({
        protocolVersion: 1,
        type: "viewer.caps",
        sessionId: SESSION_ID,
        peerId: DEVICE_ID,
        canInput: true,
        isOwner: true,
      }),
    ],
    [
      "gateway-to-device",
      JSON.stringify({
        protocolVersion: 1,
        type: "output",
        sessionId: SESSION_ID,
        data: "\u001b[1mhello\u001b[0m wörld 🙂\r\n",
      }),
    ],
    [
      "device-to-gateway",
      JSON.stringify({ protocolVersion: 1, type: "input", sessionId: SESSION_ID, data: "ls\r" }),
    ],
    ["device-to-gateway", JSON.stringify({ t: "ping" })],
    ["gateway-to-device", JSON.stringify({ t: "pong" })],
  ];
  const nonces = { "device-to-gateway": 0, "gateway-to-device": 0 };
  const transport = transcript.map(([direction, text]) => {
    const plaintext = utf8.encode(text);
    const [wire] = encryptLogicalMessage(senderFor(h, direction), plaintext);
    return {
      direction,
      nonce: nonces[direction]++,
      plaintextUtf8: text,
      plaintext: hex(plaintext),
      flags: hex(wire!.subarray(0, 1)),
      ciphertext: hex(wire!.subarray(1)),
      wire: hex(wire!),
    };
  });
  return {
    name: "primary",
    description:
      "Empty-payload NK handshake with fixed keys, then single-fragment transport messages. Each direction has its own nonce counter starting at 0.",
    prologue: hex(PROLOGUE),
    responderStaticPrivate: hex(PRIMARY_KEYS.responderStaticPrivate),
    responderStaticPublic: hex(h.s.publicKey),
    responderStaticPublicBase64Url: encodeBase64Url(h.s.publicKey),
    initiatorEphemeralPrivate: hex(PRIMARY_KEYS.initiatorEphemeralPrivate),
    initiatorEphemeralPublic: pubE(PRIMARY_KEYS.initiatorEphemeralPrivate),
    responderEphemeralPrivate: hex(PRIMARY_KEYS.responderEphemeralPrivate),
    responderEphemeralPublic: pubE(PRIMARY_KEYS.responderEphemeralPrivate),
    message1: hex(h.message1),
    message2: hex(h.message2),
    handshakeHash: hex(h.device.handshakeHash),
    transport,
  };
}

function outputFrame(data: string): string {
  return JSON.stringify({ protocolVersion: 1, type: "output", sessionId: SESSION_ID, data });
}

/** A JSON object of exactly `size` UTF-8 bytes. */
function jsonOfSize(size: number): string {
  const base = outputFrame("");
  return outputFrame("x".repeat(size - utf8.encode(base).length));
}

function buildFramingFixtures() {
  const cases = [
    {
      name: "single-fragment",
      description: "A short logical message fits one fragment with flags 0x01.",
      text: JSON.stringify({ t: "sessions.list", id: 1 }),
      direction: "device-to-gateway" as Direction,
    },
    {
      name: "exactly-one-full-fragment",
      description: "32768 bytes of plaintext is still one fragment.",
      text: jsonOfSize(GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES),
      direction: "gateway-to-device" as Direction,
    },
    {
      name: "two-fragments-boundary",
      description: "32769 bytes: a full non-final fragment (0x00) then a 1-byte final fragment.",
      text: jsonOfSize(GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES + 1),
      direction: "gateway-to-device" as Direction,
    },
    {
      name: "three-fragments",
      description:
        "An output frame whose UTF-8 encoding spans three fragments (multi-byte characters are split across fragment boundaries; reassemble bytes before decoding UTF-8).",
      text: outputFrame("ü".repeat(36_000)),
      direction: "gateway-to-device" as Direction,
    },
  ];
  return cases.map((c) => {
    const h = handshake(PRIMARY_KEYS);
    const plaintext = utf8.encode(c.text);
    const fragments = encryptLogicalMessage(senderFor(h, c.direction), plaintext);
    return {
      name: c.name,
      description: c.description,
      handshake: "primary",
      direction: c.direction,
      startNonce: 0,
      logicalMessageLength: plaintext.length,
      logicalMessageSha256: hex(sha256(plaintext)),
      logicalMessage: hex(plaintext),
      fragments: fragmentRecords(fragments, plaintext),
    };
  });
}

function buildNegativeFixtures() {
  const gatewayToDevice = (texts: Uint8Array[]) => {
    const h = handshake(PRIMARY_KEYS);
    return texts.map((t) => encryptLogicalMessage(h.gateway.send, t));
  };
  const deviceToGateway = (build: (h: ReturnType<typeof handshake>) => Uint8Array[]) =>
    build(handshake(PRIMARY_KEYS)).map(hex);

  const valid = utf8.encode(JSON.stringify({ t: "ping" }));
  const tampered = gatewayToDevice([valid])[0]![0]!;
  tampered[5]! ^= 0x01;
  const reservedBit = gatewayToDevice([valid])[0]![0]!;
  reservedBit[0] = 0x03;
  const highBit = gatewayToDevice([valid])[0]![0]!;
  highBit[0] = 0x81;

  // Five fragments: four full non-final ones (131072 bytes) and a fifth that crosses the cap.
  const oversized = deviceToGateway((h) => {
    const out: Uint8Array[] = [];
    for (let i = 0; i < 5; i++) {
      const size = i < 4 ? GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES : 1;
      const ct = h.device.send.encrypt(new Uint8Array(size).fill(0x20));
      const wire = new Uint8Array(1 + ct.length);
      wire[0] = i < 4 ? 0x00 : GATEWAY_FRAGMENT_FLAG_FINAL;
      wire.set(ct, 1);
      out.push(wire);
    }
    return out;
  });

  const encryptOne = (bytes: Uint8Array) =>
    deviceToGateway((h) => encryptLogicalMessage(h.device.send, bytes));

  const nonEmptyPayloadMessage2 = (() => {
    const s = keyPairFromPrivate(PRIMARY_KEYS.responderStaticPrivate);
    const initiator = new NoiseNKInitiator({
      remoteStaticPublicKey: s.publicKey,
      prologue: PROLOGUE,
      ephemeralPrivateKey: Uint8Array.from(PRIMARY_KEYS.initiatorEphemeralPrivate),
    });
    const responder = new NoiseNKResponder({
      staticKeyPair: s,
      prologue: PROLOGUE,
      ephemeralPrivateKey: Uint8Array.from(PRIMARY_KEYS.responderEphemeralPrivate),
    });
    responder.readMessage1(initiator.writeMessage1());
    return hex(responder.writeMessage2(utf8.encode("x")).message);
  })();

  const message1 = hex(handshake(PRIMARY_KEYS).message1);
  const tamperedMessage1 =
    message1.slice(0, 80) + (message1[80] === "0" ? "1" : "0") + message1.slice(81);

  return [
    {
      name: "tampered-ciphertext",
      description: "One ciphertext byte flipped. Decryption fails; close 4002.",
      stage: "transport",
      direction: "gateway-to-device",
      handshake: "primary",
      startNonce: 0,
      wireMessages: [{ type: "binary", data: hex(tampered) }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "reserved-flag-bit",
      description: "Flags 0x03: bit 1 is reserved. Close 4002 (valid ciphertext otherwise).",
      stage: "transport",
      direction: "gateway-to-device",
      handshake: "primary",
      startNonce: 0,
      wireMessages: [{ type: "binary", data: hex(reservedBit) }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "reserved-high-flag-bit",
      description: "Flags 0x81: bit 7 is reserved. Close 4002.",
      stage: "transport",
      direction: "gateway-to-device",
      handshake: "primary",
      startNonce: 0,
      wireMessages: [{ type: "binary", data: hex(highBit) }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "oversized-logical-message",
      description:
        "Four full non-final fragments (131072 bytes) followed by one more byte. The receiver closes 4002 when the fifth fragment would exceed 131072 bytes.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: oversized.map((data) => ({ type: "binary", data })),
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError, failsAtMessageIndex: 4 },
    },
    {
      name: "fragment-too-short",
      description: "A binary message shorter than flags + tag (17 bytes). Close 4002.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: [{ type: "binary", data: "01" + "00".repeat(15) }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "text-frame-after-handshake",
      description: "Any WebSocket text message is a protocol error. Close 4002.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: [{ type: "text", data: '{"t":"ping"}' }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "text-frame-handshake",
      description: "A text message instead of handshake message 1. Close 4002.",
      stage: "handshake",
      direction: "device-to-gateway",
      handshake: "primary",
      wireMessages: [{ type: "text", data: message1 }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "handshake-message1-wrong-length",
      description: "Message 1 must be exactly 48 bytes; 49 bytes is rejected. Close 4002.",
      stage: "handshake",
      direction: "device-to-gateway",
      handshake: "primary",
      wireMessages: [{ type: "binary", data: message1 + "00" }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "handshake-message1-tampered",
      description: "Message 1 with a flipped tag bit fails to decrypt. Close 4002.",
      stage: "handshake",
      direction: "device-to-gateway",
      handshake: "primary",
      wireMessages: [{ type: "binary", data: tamperedMessage1 }],
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "handshake-message2-nonempty-payload",
      description:
        "Message 2 carrying a 1-byte payload (49 bytes) with the primary keys. It decrypts, but v1 payloads must be empty, so the device fails the handshake.",
      stage: "handshake",
      direction: "gateway-to-device",
      handshake: "primary",
      wireMessages: [{ type: "binary", data: nonEmptyPayloadMessage2 }],
      expect: { handshakeFails: true },
    },
    {
      name: "invalid-json",
      description: "Correctly encrypted, but the plaintext is not JSON. Close 4002.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: encryptOne(utf8.encode("{not json")).map((data) => ({ type: "binary", data })),
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "invalid-utf8",
      description: "Correctly encrypted, but the plaintext is not valid UTF-8. Close 4002.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: encryptOne(Uint8Array.of(0x7b, 0x22, 0xc3, 0x28, 0x22, 0x7d)).map((data) => ({
        type: "binary",
        data,
      })),
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
    {
      name: "both-t-and-type",
      description: "A message with both `t` and `type` is a protocol error. Close 4002.",
      stage: "transport",
      direction: "device-to-gateway",
      handshake: "primary",
      startNonce: 0,
      wireMessages: encryptOne(utf8.encode('{"t":"ping","type":"input"}')).map((data) => ({
        type: "binary",
        data,
      })),
      expect: { closeCode: GATEWAY_CLOSE_CODES.protocolError },
    },
  ];
}

interface ControlCase {
  name: string;
  description: string;
  direction: Direction;
  json: string;
}

const controlValid: ControlCase[] = [
  {
    name: "pair",
    description: "First contact with a pairing code.",
    direction: "device-to-gateway",
    json: JSON.stringify({
      t: "pair",
      code: "7N4KW02M",
      device: { name: "Can's iPhone", platform: "ios", app: "1.0.0" },
    }),
  },
  {
    name: "pair-dashed-lowercase-code",
    description: "The code is matched after normalisation, so the message itself accepts any form.",
    direction: "device-to-gateway",
    json: JSON.stringify({
      t: "pair",
      id: 1,
      code: "7n4k-w02m",
      device: { name: "laptop", platform: "cli" },
    }),
  },
  {
    name: "paired",
    description: "The only message that ever carries `token`.",
    direction: "gateway-to-device",
    json: JSON.stringify({
      t: "paired",
      deviceId: DEVICE_ID,
      token: DEVICE_TOKEN,
      role: "owner",
      gateway: GATEWAY_INFO,
      addresses: ADDRESSES,
    }),
  },
  {
    name: "auth",
    description: "Every later connection.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "auth", deviceId: DEVICE_ID, token: DEVICE_TOKEN }),
  },
  {
    name: "ready-viewer",
    description: "Successful auth for a viewer device.",
    direction: "gateway-to-device",
    json: JSON.stringify({
      t: "ready",
      role: "viewer",
      gateway: GATEWAY_INFO,
      addresses: ADDRESSES,
    }),
  },
  {
    name: "sessions-list",
    description: "Request with an id.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.list", id: 1 }),
  },
  {
    name: "sessions",
    description: "Reply echoing the id.",
    direction: "gateway-to-device",
    json: JSON.stringify({
      t: "sessions",
      id: 1,
      sessions: [
        {
          id: SESSION_ID,
          title: "zsh",
          shell: "/bin/zsh",
          cwd: "/Users/can/dev/wrapper",
          createdAt: "2026-12-17T19:23:11.000Z",
          access: "rw",
        },
      ],
    }),
  },
  {
    name: "sessions-empty",
    description: "Pushed to a watcher when nothing is shared.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "sessions", sessions: [] }),
  },
  {
    name: "sessions-watch",
    description: "Subscribe to the live list.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.watch" }),
  },
  {
    name: "sessions-unwatch",
    description: "Unsubscribe.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.unwatch" }),
  },
  {
    name: "session-open",
    description: "Attach this channel to a session.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "session.open", id: 2, sessionId: SESSION_ID }),
  },
  {
    name: "session-ready-view",
    description: "Attached with view-only access.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "session.ready", id: 2, sessionId: SESSION_ID, access: "view" }),
  },
  {
    name: "ping-device",
    description: "Keepalive from the device.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "ping" }),
  },
  {
    name: "pong-gateway",
    description: "Reply from the gateway.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "pong" }),
  },
  {
    name: "addresses",
    description: "Pushed when the address list changes.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "addresses", addresses: ["ws://10.0.0.5:9727"] }),
  },
  ...GATEWAY_ERROR_CODES.map((code) => ({
    name: `error-${code.replace(/_/g, "-")}`,
    description: `Error with code ${code}.`,
    direction: "gateway-to-device" as Direction,
    json: JSON.stringify({ t: "error", id: 2, code, message: "Human readable detail." }),
  })),
  {
    name: "unknown-fields-ignored",
    description: "Unknown fields are ignored (stripped), not rejected.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.list", id: 3, future: { x: 1 } }),
  },
];

interface InvalidControlCase {
  name: string;
  description: string;
  direction: Direction;
  json: string;
  /** `invalid-control`: reply `bad_request` (or fail the opening); `protocol-error`: close 4002. */
  expect: "invalid-control" | "protocol-error";
}

const controlInvalid: InvalidControlCase[] = [
  {
    name: "unknown-t",
    description: "Unknown control message type.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.delete" }),
    expect: "invalid-control",
  },
  {
    name: "pair-missing-device",
    description: "`device` is required.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "pair", code: "7N4KW02M" }),
    expect: "invalid-control",
  },
  {
    name: "pair-empty-name",
    description: "`device.name` must be 1 to 64 characters.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "pair", code: "7N4KW02M", device: { name: "", platform: "ios" } }),
    expect: "invalid-control",
  },
  {
    name: "pair-name-too-long",
    description: "65 characters.",
    direction: "device-to-gateway",
    json: JSON.stringify({
      t: "pair",
      code: "7N4KW02M",
      device: { name: "n".repeat(65), platform: "ios" },
    }),
    expect: "invalid-control",
  },
  {
    name: "pair-name-control-character",
    description: "Names with control characters (here ESC) are rejected.",
    direction: "device-to-gateway",
    json: JSON.stringify({
      t: "pair",
      code: "7N4KW02M",
      device: { name: "evil\u001b[2J", platform: "ios" },
    }),
    expect: "invalid-control",
  },
  {
    name: "pair-uppercase-platform",
    description: "`platform` is a short lowercase string.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "pair", code: "7N4KW02M", device: { name: "x", platform: "iOS" } }),
    expect: "invalid-control",
  },
  {
    name: "auth-bad-device-id",
    description: "Device id is `dev_` plus 12 base64url characters.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "auth", deviceId: "dev_short", token: DEVICE_TOKEN }),
    expect: "invalid-control",
  },
  {
    name: "auth-bad-token-length",
    description: "Token is exactly 43 base64url characters.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "auth", deviceId: DEVICE_ID, token: DEVICE_TOKEN.slice(1) }),
    expect: "invalid-control",
  },
  {
    name: "auth-non-canonical-token",
    description: "The last character of a 32-byte base64url value must have zero padding bits.",
    direction: "device-to-gateway",
    json: JSON.stringify({
      t: "auth",
      deviceId: DEVICE_ID,
      token: `${DEVICE_TOKEN.slice(0, 42)}B`,
    }),
    expect: "invalid-control",
  },
  {
    name: "id-not-integer",
    description: "`id` is a non-negative integer.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.list", id: 1.5 }),
    expect: "invalid-control",
  },
  {
    name: "id-string",
    description: "`id` is numeric.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "sessions.list", id: "1" }),
    expect: "invalid-control",
  },
  {
    name: "gateway-message-from-device",
    description: "`ready` is not a message a device may send.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "ready", id: 1 }),
    expect: "invalid-control",
  },
  {
    name: "error-unknown-code",
    description: "Error codes are a closed set.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "error", code: "teapot", message: "x" }),
    expect: "invalid-control",
  },
  {
    name: "addresses-too-many",
    description: "At most 6 addresses.",
    direction: "gateway-to-device",
    json: JSON.stringify({
      t: "addresses",
      addresses: Array.from({ length: 7 }, (_, i) => `ws://10.0.0.${i + 1}:9727`),
    }),
    expect: "invalid-control",
  },
  {
    name: "addresses-with-path",
    description: "Addresses have no path.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "addresses", addresses: ["ws://10.0.0.1:9727/v1/channel"] }),
    expect: "invalid-control",
  },
  {
    name: "session-ready-bad-access",
    description: "`access` is `rw` or `view`.",
    direction: "gateway-to-device",
    json: JSON.stringify({ t: "session.ready", sessionId: SESSION_ID, access: "admin" }),
    expect: "invalid-control",
  },
  {
    name: "t-not-string",
    description: "Neither a string `t` nor a string `type`.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: 1 }),
    expect: "protocol-error",
  },
  {
    name: "both-t-and-type",
    description: "Both keys present.",
    direction: "device-to-gateway",
    json: JSON.stringify({ t: "ping", type: "input" }),
    expect: "protocol-error",
  },
  {
    name: "array",
    description: "Not an object.",
    direction: "gateway-to-device",
    json: "[]",
    expect: "protocol-error",
  },
];

function buildControlFixtures() {
  const classify = (direction: Direction, json: string) =>
    direction === "device-to-gateway"
      ? classifyDeviceMessage(utf8.encode(json))
      : classifyGatewayMessage(utf8.encode(json));
  const valid = controlValid.map((c) => {
    const result = classify(c.direction, c.json);
    if (result.kind !== "control") throw new Error(`fixture ${c.name} does not parse`);
    return { ...c, parsed: result.message };
  });
  const invalid = controlInvalid.map((c) => {
    const result = classify(c.direction, c.json);
    if (result.kind !== c.expect) {
      throw new Error(`fixture ${c.name}: expected ${c.expect}, got ${result.kind}`);
    }
    return c;
  });
  return { valid, invalid };
}

function buildPairingFixtures() {
  const publicKey = encodeBase64Url(
    keyPairFromPrivate(PRIMARY_KEYS.responderStaticPrivate).publicKey,
  );
  const validInputs = [
    {
      name: "basic",
      description: "Two addresses, ASCII name.",
      uri: encodePairingUri({
        publicKey,
        code: "7N4KW02M",
        name: "cans-macbook",
        addresses: ADDRESSES,
      }),
    },
    {
      name: "unicode-name-and-six-addresses",
      description: "Percent-encoded UTF-8 name with a space; the maximum of 6 addresses.",
      uri: encodePairingUri({
        publicKey,
        code: "ABCDEFGH",
        name: "Can’s MacBook Pro",
        addresses: [
          "ws://192.168.1.20:9727",
          "ws://10.0.0.7:9727",
          "ws://100.101.102.103:9727",
          "ws://cans-macbook.local:9727",
          "wss://gw.example.com",
          "wss://example.trycloudflare.com",
        ],
      }),
    },
    {
      name: "plus-is-literal",
      description: "`+` is a literal plus, never a space (matches Swift URLComponents).",
      uri: `wrapper://pair?v=1&k=${publicKey}&c=0123ZZZZ&n=a+b&a=ws%3A%2F%2F10.0.0.1%3A9727`,
    },
    {
      name: "unknown-param-ignored-and-unencoded-address",
      description:
        "Unknown parameters are ignored; an address that is not percent-encoded still parses.",
      uri: `wrapper://pair?v=1&k=${publicKey}&c=0123ZZZZ&n=box&x=1&a=ws://10.0.0.1:9727`,
    },
    {
      name: "address-normalised",
      description:
        "Addresses are normalised: lowercase host, default port and trailing slash dropped, duplicates removed.",
      uri: `wrapper://pair?v=1&k=${publicKey}&c=0123ZZZZ&n=box&a=${encodeURIComponent("WSS://GW.Example.com:443/")}&a=${encodeURIComponent("wss://gw.example.com")}`,
    },
  ];
  const valid = validInputs.map((c) => {
    const parsed = parsePairingUri(c.uri);
    if (!parsed) throw new Error(`pairing fixture ${c.name} does not parse`);
    return { ...c, parsed };
  });
  const base = (overrides: Record<string, string | null>, extra = "") => {
    const params: Record<string, string | null> = {
      v: "1",
      k: publicKey,
      c: "7N4KW02M",
      n: "box",
      a: encodeURIComponent("ws://10.0.0.1:9727"),
      ...overrides,
    };
    const parts = Object.entries(params)
      .filter(([, v]) => v !== null)
      .map(([k, v]) => `${k}=${v}`);
    return `wrapper://pair?${parts.join("&")}${extra}`;
  };
  const invalidInputs = [
    {
      name: "wrong-scheme",
      description: "Not `wrapper://pair`.",
      uri: base({}).replace("wrapper://", "https://"),
    },
    {
      name: "wrong-host",
      description: "Host must be `pair`.",
      uri: base({}).replace("//pair", "//join"),
    },
    { name: "version-2", description: "Only v=1 is understood.", uri: base({ v: "2" }) },
    { name: "missing-version", description: "`v` is required.", uri: base({ v: null }) },
    { name: "missing-key", description: "`k` is required.", uri: base({ k: null }) },
    {
      name: "short-key",
      description: "`k` is 43 characters.",
      uri: base({ k: publicKey.slice(1) }),
    },
    { name: "padded-key", description: "No base64 padding.", uri: base({ k: `${publicKey}=` }) },
    {
      name: "non-canonical-key",
      description: "Unused low bits of the last character must be zero.",
      uri: base({ k: `${publicKey.slice(0, 42)}B` }),
    },
    {
      name: "standard-base64-key",
      description: "base64url, not base64 (`+`, `/`).",
      uri: base({ k: `+/${publicKey.slice(2)}` }),
    },
    {
      name: "code-with-dash",
      description: "`c` is 8 characters without a dash.",
      uri: base({ c: "7N4K-W02M" }),
    },
    {
      name: "code-lowercase",
      description: "`c` is uppercase in a URI.",
      uri: base({ c: "7n4kw02m" }),
    },
    {
      name: "code-excluded-letter",
      description: "I, L, O, U are not in the alphabet.",
      uri: base({ c: "7N4KW0OM" }),
    },
    { name: "code-short", description: "7 characters.", uri: base({ c: "7N4KW02" }) },
    { name: "missing-name", description: "`n` is required.", uri: base({ n: null }) },
    { name: "empty-name", description: "`n` is 1 to 64 characters.", uri: base({ n: "" }) },
    {
      name: "name-control-char",
      description: "No control characters in names.",
      uri: base({ n: "a%1Bb" }),
    },
    { name: "no-address", description: "At least one address.", uri: base({ a: null }) },
    {
      name: "seven-addresses",
      description: "At most 6 addresses.",
      uri: base({}, Array.from({ length: 6 }, (_, i) => `&a=ws://10.0.0.${i + 2}:9727`).join("")),
    },
    {
      name: "address-with-path",
      description: "Addresses have no path.",
      uri: base({ a: encodeURIComponent("ws://10.0.0.1:9727/v1/channel") }),
    },
    {
      name: "address-http",
      description: "Only ws:// and wss://.",
      uri: base({ a: encodeURIComponent("http://10.0.0.1:9727") }),
    },
    {
      name: "address-userinfo",
      description: "No userinfo.",
      uri: base({ a: encodeURIComponent("ws://user:pw@10.0.0.1:9727") }),
    },
    {
      name: "duplicate-code",
      description: "Single-valued parameters must not repeat.",
      uri: base({}, "&c=ABCDEFGH"),
    },
    {
      name: "bad-percent-encoding",
      description: "Malformed percent escape.",
      uri: base({ n: "%E0%A4%A" }),
    },
    { name: "fragment", description: "No fragment.", uri: base({}, "#x") },
  ];
  for (const c of invalidInputs) {
    if (parsePairingUri(c.uri) !== null)
      throw new Error(`pairing fixture ${c.name} unexpectedly parses`);
  }
  const codes = [
    { input: "7N4KW02M", normalized: "7N4KW02M", formatted: "7N4K-W02M" },
    { input: "7n4k-w02m", normalized: "7N4KW02M", formatted: "7N4K-W02M" },
    { input: " 7N4K W02M ", normalized: "7N4KW02M", formatted: "7N4K-W02M" },
    { input: "7N4KW0OM", normalized: null, formatted: null },
    { input: "7N4KW02", normalized: null, formatted: null },
    { input: "7N4KW02MX", normalized: null, formatted: null },
    { input: "7N4K_W02M", normalized: null, formatted: null },
  ].map((c) => {
    if (normalizePairingCode(c.input) !== c.normalized) throw new Error(`code fixture ${c.input}`);
    if (c.formatted && formatPairingCode(c.input) !== c.formatted)
      throw new Error(`format ${c.input}`);
    return c;
  });
  return { valid, invalid: invalidInputs, codes };
}

function buildAddressFixtures() {
  const valid = [
    "ws://192.168.1.20:9727",
    "ws://10.1.2.3:9727",
    "ws://172.31.255.1:9727",
    "ws://100.101.102.103:9727",
    "ws://cans-macbook.local:9727",
    "ws://127.0.0.1:9728",
    "wss://example.trycloudflare.com",
    "WSS://Example.TryCloudflare.com:443/",
    "ws://8.8.8.8:9727",
    "ws://172.32.0.1:9727",
    "ws://100.128.0.1:9727",
    "ws://[fd00::1]:9727",
  ].map((input) => ({
    input,
    normalized: normalizeGatewayAddress(input),
    class: classifyGatewayAddress(input),
  }));
  const invalid = [
    "http://10.0.0.1:9727",
    "ws://10.0.0.1:9727/v1/channel",
    "ws://10.0.0.1:9727?x=1",
    "ws://10.0.0.1:9727#x",
    "ws://user@10.0.0.1:9727",
    "ws://",
    "10.0.0.1:9727",
    "ws://10.0.0.1:99999",
    "ws://10.0.0.1 :9727",
  ];
  for (const input of invalid) {
    if (normalizeGatewayAddress(input) !== null)
      throw new Error(`address ${input} should be invalid`);
  }
  return { valid, invalid };
}

export function buildGatewayFixtures() {
  return {
    fixtureFormatVersion: 1,
    protocolVersion: GATEWAY_PROTOCOL_VERSION,
    description:
      "Cross-language fixtures for GATEWAY.md (gateway protocol v1). Generated by packages/gateway/scripts/generate-fixtures.ts; do not edit by hand.",
    conventions: [
      "Byte strings are lowercase hex unless the field name ends in Base64Url or Utf8.",
      "Noise vectors (handshakes, transport, framing, negative) are byte-exact: an implementation must reproduce every wire byte from the given keys.",
      "Control message JSON is compared structurally after parsing; key order and whitespace are not significant. `parsed` is the expected result with unknown fields removed and addresses normalised.",
      "Framing cases start from a fresh `primary` handshake, so the sending CipherState has nonce `startNonce` (0).",
      "Device-to-gateway uses the first CipherState from Split(), gateway-to-device the second.",
    ],
    constants: {
      noiseProtocolName: GATEWAY_NOISE_PROTOCOL_NAME,
      prologueUtf8: GATEWAY_PROLOGUE,
      prologue: hex(PROLOGUE),
      defaultPort: GATEWAY_DEFAULT_PORT,
      defaultDevPort: GATEWAY_DEFAULT_DEV_PORT,
      channelPath: "/v1/channel",
      handshakeMessageBytes: GATEWAY_HANDSHAKE_MESSAGE_BYTES,
      fragmentFlagFinal: GATEWAY_FRAGMENT_FLAG_FINAL,
      maxFragmentPlaintextBytes: GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES,
      maxLogicalMessageBytes: GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
      maxAddresses: GATEWAY_MAX_ADDRESSES,
      pairingCodeAlphabet: PAIRING_CODE_ALPHABET,
      pairingCodeLength: PAIRING_CODE_LENGTH,
      pairingWindowTtlMs: PAIRING_WINDOW_TTL_MS,
      pairingMaxWrongCodes: PAIRING_MAX_WRONG_CODES,
      pairingMaxAttemptsPerMinute: PAIRING_MAX_ATTEMPTS_PER_MINUTE,
      authMaxFailuresPerMinute: AUTH_MAX_FAILURES_PER_MINUTE,
      maxPendingChannels: GATEWAY_MAX_PENDING_CHANNELS,
      closeCodes: GATEWAY_CLOSE_CODES,
      errorCodes: GATEWAY_ERROR_CODES,
    },
    noise: {
      handshakes: [buildHandshakeFixture()],
      publishedVectors: {
        description:
          "Upstream Noise vectors for this exact protocol (non-empty handshake payloads, different prologue). Messages alternate initiator/responder; the first two are the handshake.",
        sources: publishedVectors.sources,
        vectors: publishedVectors.vectors,
      },
    },
    framing: buildFramingFixtures(),
    negative: buildNegativeFixtures(),
    controlMessages: buildControlFixtures(),
    pairingUris: buildPairingFixtures(),
    addresses: buildAddressFixtures(),
  };
}

export const GATEWAY_FIXTURES_PATH = new URL(
  "../../protocol/fixtures/gateway-v1.json",
  import.meta.url,
).pathname;

export function serializeFixtures(fixtures: ReturnType<typeof buildGatewayFixtures>): string {
  return `${JSON.stringify(fixtures, null, 2)}\n`;
}
