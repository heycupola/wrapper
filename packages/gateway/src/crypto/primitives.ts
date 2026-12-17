/**
 * The only module that touches cryptographic primitives. Everything comes
 * from the audited noble libraries: Bun's `node:crypto` (BoringSSL) has no
 * `chacha20-poly1305` cipher, and one implementation for all primitives keeps
 * a compiled single binary self-contained.
 */
import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { x25519 } from "@noble/curves/ed25519.js";
import { hmac } from "@noble/hashes/hmac.js";
import { sha256 as nobleSha256 } from "@noble/hashes/sha2.js";

export const DH_LEN = 32;
export const HASH_LEN = 32;
export const KEY_LEN = 32;
export const TAG_LEN = 16;

export interface KeyPair {
  privateKey: Uint8Array;
  publicKey: Uint8Array;
}

export function randomBytes(n: number): Uint8Array {
  const out = new Uint8Array(n);
  crypto.getRandomValues(out);
  return out;
}

export function generateKeyPair(): KeyPair {
  const privateKey = x25519.utils.randomSecretKey();
  return { privateKey, publicKey: x25519.getPublicKey(privateKey) };
}

export function keyPairFromPrivate(privateKey: Uint8Array): KeyPair {
  if (privateKey.length !== DH_LEN) throw new Error("X25519 private key must be 32 bytes");
  return { privateKey: Uint8Array.from(privateKey), publicKey: x25519.getPublicKey(privateKey) };
}

/**
 * X25519 with an explicit all-zero check. The Noise spec (section 12.1)
 * allows rejecting low-order points; noble already throws for them, and the
 * extra check keeps us fail-closed if that ever changes.
 */
export function dh(privateKey: Uint8Array, publicKey: Uint8Array): Uint8Array {
  if (publicKey.length !== DH_LEN) throw new CryptoError("invalid public key length");
  let shared: Uint8Array;
  try {
    shared = x25519.getSharedSecret(privateKey, publicKey);
  } catch {
    throw new CryptoError("invalid public key");
  }
  let acc = 0;
  for (const b of shared) acc |= b;
  if (acc === 0) throw new CryptoError("all-zero DH output");
  return shared;
}

export function sha256(data: Uint8Array): Uint8Array {
  return nobleSha256(data);
}

export function hmacSha256(key: Uint8Array, data: Uint8Array): Uint8Array {
  return hmac(nobleSha256, key, data);
}

/** ChaCha20-Poly1305 seal; returns ciphertext with the 16-byte tag appended. */
export function aeadSeal(
  key: Uint8Array,
  nonce: Uint8Array,
  ad: Uint8Array,
  plaintext: Uint8Array,
): Uint8Array {
  return chacha20poly1305(key, nonce, ad).encrypt(plaintext);
}

/** ChaCha20-Poly1305 open; throws `CryptoError` on authentication failure. */
export function aeadOpen(
  key: Uint8Array,
  nonce: Uint8Array,
  ad: Uint8Array,
  ciphertext: Uint8Array,
): Uint8Array {
  if (ciphertext.length < TAG_LEN) throw new CryptoError("ciphertext too short");
  try {
    return chacha20poly1305(key, nonce, ad).decrypt(ciphertext);
  } catch {
    throw new CryptoError("decryption failed");
  }
}

/** Constant-time equality for secrets of public length (hashes, keys). */
export function constantTimeEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a[i]! ^ b[i]!;
  return diff === 0;
}

export function wipe(bytes: Uint8Array): void {
  bytes.fill(0);
}

export class CryptoError extends Error {
  override name = "CryptoError";
}
