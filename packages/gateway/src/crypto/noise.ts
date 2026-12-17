/**
 * `Noise_NK_25519_ChaChaPoly_SHA256`, Noise Protocol Framework revision 34.
 *
 *   NK:
 *     <- s
 *     ...
 *     -> e, es
 *     <- e, ee
 *
 * Only this one pattern is implemented, as straight-line code, so every
 * token can be checked against the spec by reading top to bottom. The
 * ephemeral key can be injected solely so test vectors and fixtures are
 * reproducible; production callers never pass it.
 */
import {
  CryptoError,
  DH_LEN,
  HASH_LEN,
  TAG_LEN,
  aeadOpen,
  aeadSeal,
  dh,
  generateKeyPair,
  hmacSha256,
  keyPairFromPrivate,
  sha256,
  type KeyPair,
} from "./primitives";

const PROTOCOL_NAME = "Noise_NK_25519_ChaChaPoly_SHA256";
const EMPTY = new Uint8Array(0);
/** 2^64 - 1 is reserved by the spec (section 5.1); reaching it means the key is exhausted. */
const MAX_NONCE = (1n << 64n) - 1n;
/** Noise caps every message at 65535 bytes (section 3). */
export const NOISE_MAX_MESSAGE_LEN = 65_535;

export class NoiseError extends Error {
  override name = "NoiseError";
}

function concat(...parts: Uint8Array[]): Uint8Array {
  let length = 0;
  for (const p of parts) length += p.length;
  const out = new Uint8Array(length);
  let offset = 0;
  for (const p of parts) {
    out.set(p, offset);
    offset += p.length;
  }
  return out;
}

/** ChaChaPoly nonce: 32 bits of zeros followed by the 64-bit little-endian counter. */
function nonceBytes(n: bigint): Uint8Array {
  const out = new Uint8Array(12);
  new DataView(out.buffer).setBigUint64(4, n, true);
  return out;
}

/** HKDF from section 4.3, specialised to two outputs (all NK needs). */
function hkdf2(chainingKey: Uint8Array, ikm: Uint8Array): [Uint8Array, Uint8Array] {
  const tempKey = hmacSha256(chainingKey, ikm);
  const out1 = hmacSha256(tempKey, Uint8Array.of(0x01));
  const out2 = hmacSha256(tempKey, concat(out1, Uint8Array.of(0x02)));
  tempKey.fill(0);
  return [out1, out2];
}

/** Noise CipherState (section 5.1). */
export class CipherState {
  #key: Uint8Array | null;
  #nonce = 0n;
  #destroyed = false;

  constructor(key: Uint8Array | null = null) {
    this.#key = key ? Uint8Array.from(key) : null;
  }

  hasKey(): boolean {
    return this.#key !== null;
  }

  /** Number of messages processed so far; exposed for tests and diagnostics. */
  get nonce(): bigint {
    return this.#nonce;
  }

  encryptWithAd(ad: Uint8Array, plaintext: Uint8Array): Uint8Array {
    if (this.#destroyed) throw new NoiseError("cipher state destroyed");
    if (!this.#key) return Uint8Array.from(plaintext);
    if (this.#nonce >= MAX_NONCE) throw new NoiseError("nonce exhausted");
    const out = aeadSeal(this.#key, nonceBytes(this.#nonce), ad, plaintext);
    this.#nonce += 1n;
    return out;
  }

  /** The nonce only advances on success, as the spec requires. */
  decryptWithAd(ad: Uint8Array, ciphertext: Uint8Array): Uint8Array {
    if (this.#destroyed) throw new NoiseError("cipher state destroyed");
    if (!this.#key) return Uint8Array.from(ciphertext);
    if (this.#nonce >= MAX_NONCE) throw new NoiseError("nonce exhausted");
    let out: Uint8Array;
    try {
      out = aeadOpen(this.#key, nonceBytes(this.#nonce), ad, ciphertext);
    } catch (err) {
      if (err instanceof CryptoError) throw new NoiseError("decryption failed");
      throw err;
    }
    this.#nonce += 1n;
    return out;
  }

  /** Transport-phase helpers: associated data is empty in the gateway protocol. */
  encrypt(plaintext: Uint8Array): Uint8Array {
    return this.encryptWithAd(EMPTY, plaintext);
  }

  decrypt(ciphertext: Uint8Array): Uint8Array {
    return this.decryptWithAd(EMPTY, ciphertext);
  }

  /** Test hook for nonce exhaustion; never used by protocol code. */
  setNonceForTesting(n: bigint): void {
    this.#nonce = n;
  }

  /** Wipes the key. A destroyed state refuses to work instead of passing data through. */
  destroy(): void {
    this.#key?.fill(0);
    this.#key = null;
    this.#destroyed = true;
  }
}

/** Noise SymmetricState (section 5.2). */
class SymmetricState {
  ck: Uint8Array;
  h: Uint8Array;
  cipher = new CipherState();

  constructor() {
    const name = new TextEncoder().encode(PROTOCOL_NAME);
    // The name is exactly HASHLEN bytes, so it is used as-is rather than hashed.
    if (name.length !== HASH_LEN) throw new Error("protocol name must be 32 bytes");
    this.h = name;
    this.ck = Uint8Array.from(name);
  }

  mixHash(data: Uint8Array): void {
    this.h = sha256(concat(this.h, data));
  }

  /** Only ever called with a fresh DH output, which is wiped afterwards. */
  mixKey(ikm: Uint8Array): void {
    const [ck, tempK] = hkdf2(this.ck, ikm);
    ikm.fill(0);
    this.ck.fill(0);
    this.ck = ck;
    this.cipher.destroy();
    this.cipher = new CipherState(tempK);
    tempK.fill(0);
  }

  encryptAndHash(plaintext: Uint8Array): Uint8Array {
    const ciphertext = this.cipher.encryptWithAd(this.h, plaintext);
    this.mixHash(ciphertext);
    return ciphertext;
  }

  decryptAndHash(ciphertext: Uint8Array): Uint8Array {
    const plaintext = this.cipher.decryptWithAd(this.h, ciphertext);
    this.mixHash(ciphertext);
    return plaintext;
  }

  split(): [CipherState, CipherState] {
    const [k1, k2] = hkdf2(this.ck, EMPTY);
    const pair: [CipherState, CipherState] = [new CipherState(k1), new CipherState(k2)];
    k1.fill(0);
    k2.fill(0);
    this.ck.fill(0);
    this.cipher.destroy();
    return pair;
  }
}

/** Result of a completed handshake. */
export interface NoiseTransport {
  /** Encrypts what this side sends. */
  send: CipherState;
  /** Decrypts what this side receives. */
  receive: CipherState;
  /** `h` after the last handshake message; useful for channel binding and tests. */
  handshakeHash: Uint8Array;
}

function initialize(prologue: Uint8Array, responderStatic: Uint8Array): SymmetricState {
  const ss = new SymmetricState();
  ss.mixHash(prologue);
  // Pre-message pattern `<- s`: both sides hash the responder's static key.
  ss.mixHash(responderStatic);
  return ss;
}

export interface InitiatorOptions {
  /** The gateway's static X25519 public key (from the pairing URI). */
  remoteStaticPublicKey: Uint8Array;
  prologue: Uint8Array;
  /** Test vectors only. */
  ephemeralPrivateKey?: Uint8Array;
}

/** Device side. Call `writeMessage1`, then `readMessage2`; each exactly once. */
export class NoiseNKInitiator {
  #ss: SymmetricState;
  #e: KeyPair;
  #rs: Uint8Array;
  #step: 0 | 1 | 2 = 0;

  constructor(opts: InitiatorOptions) {
    if (opts.remoteStaticPublicKey.length !== DH_LEN) throw new NoiseError("invalid remote key");
    this.#rs = Uint8Array.from(opts.remoteStaticPublicKey);
    this.#ss = initialize(opts.prologue, this.#rs);
    this.#e = opts.ephemeralPrivateKey
      ? keyPairFromPrivate(opts.ephemeralPrivateKey)
      : generateKeyPair();
  }

  /** `-> e, es` */
  writeMessage1(payload: Uint8Array = EMPTY): Uint8Array {
    if (this.#step !== 0) throw new NoiseError("handshake out of order");
    this.#step = 1;
    this.#ss.mixHash(this.#e.publicKey);
    this.#ss.mixKey(dhOrFail(this.#e.privateKey, this.#rs));
    const message = concat(this.#e.publicKey, this.#ss.encryptAndHash(payload));
    if (message.length > NOISE_MAX_MESSAGE_LEN) throw new NoiseError("message too long");
    return message;
  }

  /** `<- e, ee`. Throws `NoiseError` on any failure; the object is then unusable. */
  readMessage2(message: Uint8Array): { payload: Uint8Array; transport: NoiseTransport } {
    if (this.#step !== 1) throw new NoiseError("handshake out of order");
    this.#step = 2;
    try {
      if (message.length < DH_LEN + TAG_LEN || message.length > NOISE_MAX_MESSAGE_LEN) {
        throw new NoiseError("invalid handshake message length");
      }
      const re = message.subarray(0, DH_LEN);
      this.#ss.mixHash(re);
      this.#ss.mixKey(dhOrFail(this.#e.privateKey, re));
      const payload = this.#ss.decryptAndHash(message.subarray(DH_LEN));
      const handshakeHash = Uint8Array.from(this.#ss.h);
      const [c1, c2] = this.#ss.split();
      return { payload, transport: { send: c1, receive: c2, handshakeHash } };
    } finally {
      this.#e.privateKey.fill(0);
    }
  }
}

export interface ResponderOptions {
  staticKeyPair: KeyPair;
  prologue: Uint8Array;
  /** Test vectors only. */
  ephemeralPrivateKey?: Uint8Array;
}

/** Gateway side. Call `readMessage1`, then `writeMessage2`; each exactly once. */
export class NoiseNKResponder {
  #ss: SymmetricState;
  #s: KeyPair;
  #e: KeyPair;
  #re: Uint8Array | null = null;
  #step: 0 | 1 | 2 = 0;

  constructor(opts: ResponderOptions) {
    this.#s = opts.staticKeyPair;
    this.#ss = initialize(opts.prologue, this.#s.publicKey);
    this.#e = opts.ephemeralPrivateKey
      ? keyPairFromPrivate(opts.ephemeralPrivateKey)
      : generateKeyPair();
  }

  /** `-> e, es`. Returns the decrypted payload; throws `NoiseError` on failure. */
  readMessage1(message: Uint8Array): Uint8Array {
    if (this.#step !== 0) throw new NoiseError("handshake out of order");
    this.#step = 1;
    if (message.length < DH_LEN + TAG_LEN || message.length > NOISE_MAX_MESSAGE_LEN) {
      throw new NoiseError("invalid handshake message length");
    }
    const re = Uint8Array.from(message.subarray(0, DH_LEN));
    this.#ss.mixHash(re);
    this.#ss.mixKey(dhOrFail(this.#s.privateKey, re));
    const payload = this.#ss.decryptAndHash(message.subarray(DH_LEN));
    this.#re = re;
    return payload;
  }

  /** `<- e, ee` */
  writeMessage2(payload: Uint8Array = EMPTY): { message: Uint8Array; transport: NoiseTransport } {
    if (this.#step !== 1 || !this.#re) throw new NoiseError("handshake out of order");
    this.#step = 2;
    try {
      this.#ss.mixHash(this.#e.publicKey);
      this.#ss.mixKey(dhOrFail(this.#e.privateKey, this.#re));
      const message = concat(this.#e.publicKey, this.#ss.encryptAndHash(payload));
      if (message.length > NOISE_MAX_MESSAGE_LEN) throw new NoiseError("message too long");
      const handshakeHash = Uint8Array.from(this.#ss.h);
      const [c1, c2] = this.#ss.split();
      return { message, transport: { send: c2, receive: c1, handshakeHash } };
    } finally {
      this.#e.privateKey.fill(0);
    }
  }
}

function dhOrFail(privateKey: Uint8Array, publicKey: Uint8Array): Uint8Array {
  try {
    return dh(privateKey, publicKey);
  } catch (err) {
    if (err instanceof CryptoError) throw new NoiseError(err.message);
    throw err;
  }
}
