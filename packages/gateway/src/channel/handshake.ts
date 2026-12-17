/**
 * Gateway protocol v1 rules layered on the generic Noise NK handshake
 * (section 3.1): fixed prologue, empty payloads, exactly 48-byte messages,
 * binary WebSocket messages only. Shared by the gateway, the TypeScript
 * client and the fixture tests so all three enforce the same rules.
 */
import { GATEWAY_HANDSHAKE_MESSAGE_BYTES, GATEWAY_PROLOGUE } from "@repo/protocol";
import {
  NoiseError,
  NoiseNKInitiator,
  NoiseNKResponder,
  type NoiseTransport,
} from "../crypto/noise";
import type { KeyPair } from "../crypto/primitives";
import { ChannelProtocolError } from "./framing";

export const PROLOGUE_BYTES = new TextEncoder().encode(GATEWAY_PROLOGUE);

export type WireData = string | Uint8Array;

function binary(data: WireData): Uint8Array {
  if (typeof data === "string") throw new ChannelProtocolError("text frame");
  return data;
}

function exactLength(message: Uint8Array): Uint8Array {
  if (message.length !== GATEWAY_HANDSHAKE_MESSAGE_BYTES) {
    throw new ChannelProtocolError("handshake message must be 48 bytes");
  }
  return message;
}

/** Gateway side: consume message 1, produce message 2. Throws `ChannelProtocolError`. */
export function respondToHandshake(
  staticKeyPair: KeyPair,
  message1: WireData,
  testEphemeral?: Uint8Array,
): { message2: Uint8Array; transport: NoiseTransport } {
  const responder = new NoiseNKResponder({
    staticKeyPair,
    prologue: PROLOGUE_BYTES,
    ephemeralPrivateKey: testEphemeral,
  });
  try {
    const payload = responder.readMessage1(exactLength(binary(message1)));
    if (payload.length !== 0) throw new ChannelProtocolError("handshake payload must be empty");
    const { message, transport } = responder.writeMessage2();
    return { message2: message, transport };
  } catch (err) {
    if (err instanceof NoiseError) throw new ChannelProtocolError(err.message);
    throw err;
  }
}

/** Device side. Send `message1`, then pass the reply to `finish`. */
export function initiateHandshake(
  gatewayPublicKey: Uint8Array,
  testEphemeral?: Uint8Array,
): { message1: Uint8Array; finish(message2: WireData): NoiseTransport } {
  const initiator = new NoiseNKInitiator({
    remoteStaticPublicKey: gatewayPublicKey,
    prologue: PROLOGUE_BYTES,
    ephemeralPrivateKey: testEphemeral,
  });
  const message1 = initiator.writeMessage1();
  return {
    message1,
    finish(message2) {
      try {
        const { payload, transport } = initiator.readMessage2(exactLength(binary(message2)));
        if (payload.length !== 0) throw new ChannelProtocolError("handshake payload must be empty");
        return transport;
      } catch (err) {
        if (err instanceof NoiseError) throw new ChannelProtocolError(err.message);
        throw err;
      }
    },
  };
}
