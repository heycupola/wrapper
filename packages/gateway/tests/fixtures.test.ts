import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  classifyDeviceMessage,
  classifyGatewayMessage,
  decodeHex,
  encodeHex,
} from "@repo/protocol";
import { ChannelProtocolError, FragmentReassembler, SecureChannel } from "../src/channel/framing";
import { initiateHandshake, respondToHandshake } from "../src/channel/handshake";
import { keyPairFromPrivate } from "../src/crypto/primitives";
import {
  GATEWAY_FIXTURES_PATH,
  buildGatewayFixtures,
  serializeFixtures,
} from "../scripts/fixtures";

const committed = JSON.parse(readFileSync(GATEWAY_FIXTURES_PATH, "utf8"));
const fixtures = buildGatewayFixtures();
const hex = (s: string): Uint8Array => decodeHex(s)!;
const primary = fixtures.noise.handshakes[0]!;

function freshPrimary() {
  const s = keyPairFromPrivate(hex(primary.responderStaticPrivate));
  const device = initiateHandshake(s.publicKey, hex(primary.initiatorEphemeralPrivate));
  const gateway = respondToHandshake(s, device.message1, hex(primary.responderEphemeralPrivate));
  return { device: device.finish(gateway.message2), gateway: gateway.transport };
}

describe("gateway-v1.json", () => {
  test("is up to date with scripts/fixtures.ts (run `bun run fixtures`)", () => {
    expect(committed).toEqual(JSON.parse(serializeFixtures(fixtures)));
  });

  test("primary handshake reproduces through the v1 handshake helpers", () => {
    const s = keyPairFromPrivate(hex(primary.responderStaticPrivate));
    expect(encodeHex(s.publicKey)).toBe(primary.responderStaticPublic);
    const device = initiateHandshake(s.publicKey, hex(primary.initiatorEphemeralPrivate));
    expect(encodeHex(device.message1)).toBe(primary.message1);
    const gateway = respondToHandshake(s, device.message1, hex(primary.responderEphemeralPrivate));
    expect(encodeHex(gateway.message2)).toBe(primary.message2);
    const transport = device.finish(gateway.message2);
    expect(encodeHex(transport.handshakeHash)).toBe(primary.handshakeHash);
  });

  test("transport messages decrypt and classify in both directions", () => {
    const { device, gateway } = freshPrimary();
    for (const m of primary.transport) {
      const receiver = new FragmentReassembler(
        m.direction === "device-to-gateway" ? gateway.receive : device.receive,
      );
      // Reassemblers are per-message here, so share the receive CipherState across iterations.
      const logical = receiver.push(hex(m.wire));
      expect(logical).not.toBeNull();
      expect(new TextDecoder().decode(logical!)).toBe(m.plaintextUtf8);
      const kind =
        m.direction === "device-to-gateway"
          ? classifyDeviceMessage(logical!).kind
          : classifyGatewayMessage(logical!).kind;
      expect(["control", "session"]).toContain(kind);
    }
  });

  for (const c of fixtures.framing) {
    test(`framing: ${c.name}`, () => {
      const { device, gateway } = freshPrimary();
      const receive = c.direction === "device-to-gateway" ? gateway.receive : device.receive;
      const reassembler = new FragmentReassembler(receive);
      let result: Uint8Array | null = null;
      c.fragments.forEach((f, i) => {
        result = reassembler.push(hex(f.wire));
        expect(result === null).toBe(i < c.fragments.length - 1);
      });
      expect(encodeHex(result!)).toBe(c.logicalMessage);
    });
  }

  for (const c of fixtures.negative) {
    test(`negative: ${c.name}`, () => {
      if (c.stage === "handshake") {
        const s = keyPairFromPrivate(hex(primary.responderStaticPrivate));
        const message = c.wireMessages[0]!;
        const data = message.type === "text" ? message.data : hex(message.data);
        if (c.direction === "device-to-gateway") {
          expect(() => respondToHandshake(s, data)).toThrow(ChannelProtocolError);
        } else {
          const device = initiateHandshake(s.publicKey, hex(primary.initiatorEphemeralPrivate));
          expect(() => device.finish(data)).toThrow(ChannelProtocolError);
        }
        return;
      }
      const { device, gateway } = freshPrimary();
      const transport = c.direction === "device-to-gateway" ? gateway : device;
      const channel = new SecureChannel(transport, () => {});
      const classify =
        c.direction === "device-to-gateway" ? classifyDeviceMessage : classifyGatewayMessage;
      let failedAt = -1;
      c.wireMessages.forEach((m, i) => {
        if (failedAt >= 0) return;
        try {
          const logical = channel.receive(m.type === "text" ? m.data : hex(m.data));
          if (logical && classify(logical).kind === "protocol-error") failedAt = i;
        } catch (err) {
          expect(err).toBeInstanceOf(ChannelProtocolError);
          failedAt = i;
        }
      });
      const expected = c.expect as { failsAtMessageIndex?: number; closeCode?: number };
      expect(expected.closeCode).toBe(4002);
      expect(failedAt).toBe(expected.failsAtMessageIndex ?? c.wireMessages.length - 1);
    });
  }
});
