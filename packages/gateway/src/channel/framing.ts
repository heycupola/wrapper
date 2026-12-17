/**
 * Section 3.2 framing over any "send one binary message / receive one binary
 * message" transport. A logical message (one UTF-8 JSON object) is split into
 * fragments of at most 32768 plaintext bytes; each fragment is one Noise
 * transport message prefixed by a flags byte.
 */
import {
  GATEWAY_AEAD_TAG_BYTES,
  GATEWAY_CLOSE_CODES,
  GATEWAY_FRAGMENT_FLAG_FINAL,
  GATEWAY_FRAGMENT_RESERVED_MASK,
  GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES,
  GATEWAY_MAX_FRAGMENT_WIRE_BYTES,
  GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
} from "@repo/protocol";
import { NoiseError, type CipherState, type NoiseTransport } from "../crypto/noise";

/** Any framing or decryption failure. Always maps to close code 4002. */
export class ChannelProtocolError extends Error {
  override name = "ChannelProtocolError";
  readonly closeCode = GATEWAY_CLOSE_CODES.protocolError;
}

/** Encrypt one logical message into wire fragments, in order. */
export function encryptLogicalMessage(
  cipher: CipherState,
  plaintext: Uint8Array,
  maxMessageBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
): Uint8Array[] {
  if (plaintext.length === 0) throw new Error("logical message must not be empty");
  if (plaintext.length > maxMessageBytes) throw new Error("logical message too large");
  const fragments: Uint8Array[] = [];
  for (let offset = 0; offset < plaintext.length; offset += GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES) {
    const end = Math.min(offset + GATEWAY_MAX_FRAGMENT_PLAINTEXT_BYTES, plaintext.length);
    const ciphertext = cipher.encrypt(plaintext.subarray(offset, end));
    const fragment = new Uint8Array(1 + ciphertext.length);
    fragment[0] = end === plaintext.length ? GATEWAY_FRAGMENT_FLAG_FINAL : 0;
    fragment.set(ciphertext, 1);
    fragments.push(fragment);
  }
  return fragments;
}

/**
 * Reassembles fragments into logical messages. Memory is bounded by
 * `maxMessageBytes` regardless of what the peer sends. After the first error
 * the instance refuses further input: the channel must be closed.
 */
export class FragmentReassembler {
  #parts: Uint8Array[] = [];
  #size = 0;
  #failed = false;

  constructor(
    private readonly cipher: CipherState,
    private readonly maxMessageBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  ) {}

  /** Returns the logical message when `fragment` completes one, else null. Throws `ChannelProtocolError`. */
  push(fragment: Uint8Array): Uint8Array | null {
    if (this.#failed) throw new ChannelProtocolError("channel already failed");
    try {
      return this.#push(fragment);
    } catch (err) {
      this.#failed = true;
      this.#parts = [];
      if (err instanceof ChannelProtocolError) throw err;
      if (err instanceof NoiseError) throw new ChannelProtocolError(err.message);
      throw err;
    }
  }

  #push(fragment: Uint8Array): Uint8Array | null {
    if (fragment.length < 1 + GATEWAY_AEAD_TAG_BYTES) {
      throw new ChannelProtocolError("fragment too short");
    }
    if (fragment.length > GATEWAY_MAX_FRAGMENT_WIRE_BYTES) {
      throw new ChannelProtocolError("fragment too long");
    }
    const flags = fragment[0]!;
    if ((flags & GATEWAY_FRAGMENT_RESERVED_MASK) !== 0) {
      throw new ChannelProtocolError("reserved flag bit set");
    }
    // Check the bound before decrypting so an oversized message costs no AEAD work.
    const plaintextLength = fragment.length - 1 - GATEWAY_AEAD_TAG_BYTES;
    if (this.#size + plaintextLength > this.maxMessageBytes) {
      throw new ChannelProtocolError("logical message too large");
    }
    const plaintext = this.cipher.decrypt(fragment.subarray(1));
    this.#parts.push(plaintext);
    this.#size += plaintext.length;
    if ((flags & GATEWAY_FRAGMENT_FLAG_FINAL) === 0) return null;

    const parts = this.#parts;
    const size = this.#size;
    this.#parts = [];
    this.#size = 0;
    if (parts.length === 1) return parts[0]!;
    const message = new Uint8Array(size);
    let offset = 0;
    for (const part of parts) {
      message.set(part, offset);
      offset += part.length;
    }
    return message;
  }
}

/**
 * Both directions of one encrypted channel. `sink` must deliver each
 * fragment as one binary WebSocket message, in order; a dropped fragment
 * desynchronises the Noise nonces, so a sink that cannot deliver must close
 * the transport.
 */
export class SecureChannel {
  readonly #send: CipherState;
  readonly #reassembler: FragmentReassembler;
  readonly #encoder = new TextEncoder();

  constructor(
    transport: NoiseTransport,
    private readonly sink: (fragment: Uint8Array) => void,
    private readonly maxMessageBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  ) {
    this.#send = transport.send;
    this.#reassembler = new FragmentReassembler(transport.receive, maxMessageBytes);
  }

  /** Byte length a JSON value would occupy as a logical message. */
  static encodedLength(value: unknown): number {
    return new TextEncoder().encode(JSON.stringify(value)).length;
  }

  sendBytes(plaintext: Uint8Array): void {
    for (const fragment of encryptLogicalMessage(this.#send, plaintext, this.maxMessageBytes)) {
      this.sink(fragment);
    }
  }

  sendJson(value: unknown): void {
    this.sendBytes(this.#encoder.encode(JSON.stringify(value)));
  }

  /**
   * Feed one received WebSocket message. Returns a complete logical message
   * or null. Text messages are a protocol error (section 2).
   */
  receive(data: string | Uint8Array): Uint8Array | null {
    if (typeof data === "string") throw new ChannelProtocolError("text frame");
    return this.#reassembler.push(data);
  }

  destroy(): void {
    this.#send.destroy();
  }
}
