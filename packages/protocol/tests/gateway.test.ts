import { describe, expect, test } from "bun:test";
import {
  PAIRING_CODE_ALPHABET,
  classifyDeviceMessage,
  decodeBase64Url,
  decodeHex,
  encodeBase64Url,
  encodeHex,
  encodePairingUri,
  generatePairingCode,
  isValidDisplayName,
  parseDeviceControlMessage,
  parseGatewayControlMessage,
  parsePairingUri,
} from "../index";

const KEY = encodeBase64Url(new Uint8Array(32).fill(0xab));

describe("base64url", () => {
  test("round-trips every length", () => {
    for (let n = 0; n < 40; n++) {
      const bytes = Uint8Array.from({ length: n }, (_, i) => (i * 37 + n) & 0xff);
      const text = encodeBase64Url(bytes);
      expect(text).not.toContain("=");
      expect(Array.from(decodeBase64Url(text)!)).toEqual(Array.from(bytes));
      expect(text).toBe(Buffer.from(bytes).toString("base64url"));
    }
  });

  test("rejects padding, invalid characters, impossible lengths and non-canonical tails", () => {
    expect(decodeBase64Url("AA==")).toBeNull();
    expect(decodeBase64Url("A+B/")).toBeNull();
    expect(decodeBase64Url("A")).toBeNull();
    expect(decodeBase64Url("AB")).toBeNull();
    expect(decodeBase64Url("AA")).not.toBeNull();
  });

  test("hex is strict lowercase", () => {
    expect(encodeHex(Uint8Array.of(0, 255))).toBe("00ff");
    expect(decodeHex("00FF")).toBeNull();
    expect(decodeHex("0")).toBeNull();
  });
});

describe("pairing codes", () => {
  test("generated codes use the alphabet and the full symbol range", () => {
    const seen = new Set<string>();
    for (let i = 0; i < 500; i++) {
      const code = generatePairingCode();
      expect(code).toMatch(/^[0-9A-HJKMNP-TV-Z]{8}$/);
      for (const ch of code) seen.add(ch);
    }
    expect(seen.size).toBe(PAIRING_CODE_ALPHABET.length);
  });

  test("generation maps each byte to its low 5 bits", () => {
    expect(generatePairingCode(() => Uint8Array.of(0, 31, 32, 255, 1, 2, 3, 4))).toBe("0Z0Z1234");
  });
});

describe("pairing URI", () => {
  test("encode then parse round-trips", () => {
    const uri = encodePairingUri({
      publicKey: KEY,
      code: "abcd-efgh",
      name: "Can's Mac & co",
      addresses: ["ws://10.0.0.2:9727", "wss://x.trycloudflare.com"],
    });
    expect(uri).not.toContain(" ");
    expect(parsePairingUri(uri)).toEqual({
      version: 1,
      publicKey: KEY,
      code: "ABCDEFGH",
      name: "Can's Mac & co",
      addresses: ["ws://10.0.0.2:9727", "wss://x.trycloudflare.com"],
    });
  });

  test("encode refuses invalid input", () => {
    const ok = { publicKey: KEY, code: "ABCDEFGH", name: "x", addresses: ["ws://10.0.0.1:1"] };
    expect(() => encodePairingUri({ ...ok, publicKey: "x" })).toThrow();
    expect(() => encodePairingUri({ ...ok, code: "ABC" })).toThrow();
    expect(() => encodePairingUri({ ...ok, addresses: [] })).toThrow();
    expect(() => encodePairingUri({ ...ok, addresses: ["http://x"] })).toThrow();
    expect(() => encodePairingUri({ ...ok, name: "\u0007" })).toThrow();
  });

  test("rejects oversized input without parsing", () => {
    expect(parsePairingUri(`wrapper://pair?v=1&n=${"a".repeat(3000)}`)).toBeNull();
  });
});

describe("display names", () => {
  test("counts code points and refuses spoofing characters", () => {
    expect(isValidDisplayName("🙂".repeat(64), 64)).toBe(true);
    expect(isValidDisplayName("🙂".repeat(65), 64)).toBe(false);
    expect(isValidDisplayName("abc\u202Eevil", 64)).toBe(false);
    expect(isValidDisplayName("tab\there", 64)).toBe(false);
    expect(isValidDisplayName("   ", 64)).toBe(false);
    expect(isValidDisplayName("\ud800", 64)).toBe(false);
  });
});

describe("control message codec", () => {
  test("parse helpers return null instead of throwing", () => {
    expect(parseDeviceControlMessage("not json")).toBeNull();
    expect(parseDeviceControlMessage('{"t":"paired"}')).toBeNull();
    expect(parseGatewayControlMessage('{"t":"pong"}')).toEqual({ t: "pong" });
    expect(parseGatewayControlMessage(new Uint8Array([0xff]))).toBeNull();
  });

  test("invalid control keeps a valid id so the error reply can echo it", () => {
    const result = classifyDeviceMessage(new TextEncoder().encode('{"t":"nope","id":7}'));
    expect(result).toEqual({ kind: "invalid-control", t: "nope", id: 7 });
  });

  test("session frames are recognised", () => {
    const result = classifyDeviceMessage(
      new TextEncoder().encode('{"type":"input","sessionId":"ABCDEFGHJKLM","data":"x"}'),
    );
    expect(result.kind).toBe("session");
  });

  test("a leading BOM is a protocol error", () => {
    const bytes = new TextEncoder().encode('\uFEFF{"t":"ping"}');
    expect(classifyDeviceMessage(bytes).kind).toBe("protocol-error");
  });

  test("messages over the limit are rejected before parsing", () => {
    const bytes = new TextEncoder().encode(`{"t":"ping","x":"${"a".repeat(131_072)}"}`);
    expect(classifyDeviceMessage(bytes)).toEqual({ kind: "protocol-error", reason: "too large" });
  });
});
