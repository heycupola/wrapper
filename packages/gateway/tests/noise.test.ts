/**
 * Noise NK against the published test vectors.
 *
 * Sources (vendored in `vectors/noise-nk-25519-chachapoly-sha256.json`, only
 * the `Noise_NK_25519_ChaChaPoly_SHA256` entries):
 * - cacophony: https://github.com/haskell-cryptography/cacophony/blob/master/vectors/cacophony.txt
 * - snow:      https://github.com/mcginty/snow/blob/main/tests/vectors/snow.txt
 */
import { describe, expect, test } from "bun:test";
import { decodeHex, encodeHex } from "@repo/protocol";
import { CipherState, NoiseError, NoiseNKInitiator, NoiseNKResponder } from "../src/crypto/noise";
import { generateKeyPair, keyPairFromPrivate } from "../src/crypto/primitives";
import vectors from "./vectors/noise-nk-25519-chachapoly-sha256.json";

const hex = (s: string): Uint8Array => decodeHex(s)!;

describe("Noise_NK_25519_ChaChaPoly_SHA256 published vectors", () => {
  expect(vectors.vectors.length).toBe(2);

  for (const v of vectors.vectors) {
    test(`${v.source}: handshake and transport reproduce byte for byte`, () => {
      const responderStatic = keyPairFromPrivate(hex(v.resp_static));
      expect(encodeHex(responderStatic.publicKey)).toBe(v.init_remote_static);

      const initiator = new NoiseNKInitiator({
        remoteStaticPublicKey: hex(v.init_remote_static),
        prologue: hex(v.init_prologue),
        ephemeralPrivateKey: hex(v.init_ephemeral),
      });
      const responder = new NoiseNKResponder({
        staticKeyPair: responderStatic,
        prologue: hex(v.resp_prologue),
        ephemeralPrivateKey: hex(v.resp_ephemeral),
      });

      const [m1, m2, ...transportMessages] = v.messages;
      const msg1 = initiator.writeMessage1(hex(m1!.payload));
      expect(encodeHex(msg1)).toBe(m1!.ciphertext);
      expect(encodeHex(responder.readMessage1(msg1))).toBe(m1!.payload);

      const { message: msg2, transport: resp } = responder.writeMessage2(hex(m2!.payload));
      expect(encodeHex(msg2)).toBe(m2!.ciphertext);
      const { payload, transport: init } = initiator.readMessage2(msg2);
      expect(encodeHex(payload)).toBe(m2!.payload);

      expect(encodeHex(init.handshakeHash)).toBe(encodeHex(resp.handshakeHash));
      if ("handshake_hash" in v && v.handshake_hash) {
        expect(encodeHex(init.handshakeHash)).toBe(v.handshake_hash);
      }

      transportMessages.forEach((m, i) => {
        const fromInitiator = i % 2 === 0;
        const [sender, receiver] = fromInitiator ? [init, resp] : [resp, init];
        const ct = sender.send.encrypt(hex(m.payload));
        expect(encodeHex(ct)).toBe(m.ciphertext);
        expect(encodeHex(receiver.receive.decrypt(ct))).toBe(m.payload);
      });
    });
  }
});

describe("Noise NK failure handling", () => {
  const prologue = new TextEncoder().encode("wrapper-gateway/1");

  function pair() {
    const s = generateKeyPair();
    return {
      s,
      initiator: new NoiseNKInitiator({ remoteStaticPublicKey: s.publicKey, prologue }),
      responder: new NoiseNKResponder({ staticKeyPair: s, prologue }),
    };
  }

  test("empty payload handshake produces 48-byte messages", () => {
    const { initiator, responder } = pair();
    const m1 = initiator.writeMessage1();
    expect(m1.length).toBe(48);
    expect(responder.readMessage1(m1).length).toBe(0);
    const { message } = responder.writeMessage2();
    expect(message.length).toBe(48);
    expect(initiator.readMessage2(message).payload.length).toBe(0);
  });

  test("responder rejects message 1 for a different static key", () => {
    const { responder } = pair();
    const other = new NoiseNKInitiator({
      remoteStaticPublicKey: generateKeyPair().publicKey,
      prologue,
    });
    expect(() => responder.readMessage1(other.writeMessage1())).toThrow(NoiseError);
  });

  test("responder rejects a different prologue", () => {
    const { s } = pair();
    const initiator = new NoiseNKInitiator({
      remoteStaticPublicKey: s.publicKey,
      prologue: new TextEncoder().encode("other"),
    });
    const responder = new NoiseNKResponder({ staticKeyPair: s, prologue });
    expect(() => responder.readMessage1(initiator.writeMessage1())).toThrow(NoiseError);
  });

  test("tampered message 1 and message 2 fail", () => {
    const a = pair();
    const m1 = a.initiator.writeMessage1();
    m1[40]! ^= 1;
    expect(() => a.responder.readMessage1(m1)).toThrow(NoiseError);

    const b = pair();
    b.responder.readMessage1(b.initiator.writeMessage1());
    const { message } = b.responder.writeMessage2();
    message[47]! ^= 0x80;
    expect(() => b.initiator.readMessage2(message)).toThrow(NoiseError);
  });

  test("short messages and out-of-order calls fail", () => {
    const { initiator, responder } = pair();
    expect(() => responder.readMessage1(new Uint8Array(47))).toThrow(NoiseError);
    expect(() => responder.writeMessage2()).toThrow(NoiseError);
    expect(() => initiator.readMessage2(new Uint8Array(48))).toThrow(NoiseError);
  });

  test("low-order (all-zero) ephemeral key is rejected", () => {
    const { responder } = pair();
    expect(() => responder.readMessage1(new Uint8Array(48))).toThrow(NoiseError);
  });

  test("transport decryption failure does not advance the nonce", () => {
    const { initiator, responder } = pair();
    responder.readMessage1(initiator.writeMessage1());
    const { message, transport: resp } = responder.writeMessage2();
    const { transport: init } = initiator.readMessage2(message);
    const ct = init.send.encrypt(new Uint8Array([1, 2, 3]));
    const bad = Uint8Array.from(ct);
    bad[0]! ^= 1;
    expect(() => resp.receive.decrypt(bad)).toThrow(NoiseError);
    expect(resp.receive.nonce).toBe(0n);
    expect(Array.from(resp.receive.decrypt(ct))).toEqual([1, 2, 3]);
    // A replay of the same ciphertext uses the next nonce and fails.
    expect(() => resp.receive.decrypt(ct)).toThrow(NoiseError);
  });

  test("nonce exhaustion refuses to encrypt or decrypt", () => {
    const cs = new CipherState(new Uint8Array(32).fill(7));
    cs.setNonceForTesting((1n << 64n) - 2n);
    cs.encrypt(new Uint8Array(1));
    expect(() => cs.encrypt(new Uint8Array(1))).toThrow("nonce exhausted");
    expect(() => cs.decrypt(new Uint8Array(17))).toThrow("nonce exhausted");
  });
});
