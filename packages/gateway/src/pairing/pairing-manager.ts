import {
  PAIRING_MAX_ATTEMPTS_PER_MINUTE,
  PAIRING_MAX_WRONG_CODES,
  PAIRING_WINDOW_TTL_MS,
  encodeBase64Url,
  generatePairingCode,
  normalizePairingCode,
  type GatewayRole,
} from "@repo/protocol";
import { constantTimeEqual, randomBytes } from "../crypto/primitives";
import { systemClock, type Clock } from "../util/runtime";
import { SlidingWindowLimiter } from "./rate-limit";

export type PairingStatus =
  | { state: "open"; expiresAt: number }
  | { state: "paired"; deviceId: string }
  | { state: "expired" }
  | { state: "cancelled" }
  /** Closed after too many wrong codes. */
  | { state: "invalidated" };

export interface PairingWindowInfo {
  windowId: string;
  code: string;
  role: GatewayRole;
  createdAt: number;
  expiresAt: number;
}

interface Window extends PairingWindowInfo {
  wrongCodes: number;
  status: PairingStatus;
}

export type PairingAttempt =
  | { ok: true; windowId: string; role: GatewayRole }
  | { ok: false; error: "invalid_code" | "expired_code" | "rate_limited" };

export interface PairingManagerOptions {
  clock?: Clock;
  ttlMs?: number;
  maxWrongCodes?: number;
  maxAttemptsPerMinute?: number;
}

/** Closed windows are remembered briefly so `status`/`wait` can report the outcome. */
const HISTORY_LIMIT = 16;

/**
 * Section 6 pairing windows. At most one window is open at a time: opening a
 * new one cancels the previous, so a wrong-code counter and a code always
 * refer to the same window and a stale QR on screen stops working.
 */
export class PairingManager {
  readonly #clock: Clock;
  readonly #ttlMs: number;
  readonly #maxWrong: number;
  readonly #attempts: SlidingWindowLimiter;
  #current: Window | null = null;
  /** Most recently opened window, open or not; tells `expired_code` from `invalid_code`. */
  #latest: Window | null = null;
  readonly #history = new Map<string, Window>();
  readonly #waiters = new Map<string, Set<(status: PairingStatus) => void>>();
  readonly #listeners = new Set<() => void>();

  constructor(opts: PairingManagerOptions = {}) {
    this.#clock = opts.clock ?? systemClock;
    this.#ttlMs = opts.ttlMs ?? PAIRING_WINDOW_TTL_MS;
    this.#maxWrong = opts.maxWrongCodes ?? PAIRING_MAX_WRONG_CODES;
    this.#attempts = new SlidingWindowLimiter(
      opts.maxAttemptsPerMinute ?? PAIRING_MAX_ATTEMPTS_PER_MINUTE,
      60_000,
      this.#clock,
    );
  }

  /** Called whenever a window opens or closes (the idle timer listens). */
  onChange(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  open(role: GatewayRole): PairingWindowInfo {
    this.#expireIfDue();
    if (this.#current) this.#close(this.#current, { state: "cancelled" });
    const now = this.#clock.now();
    const window: Window = {
      windowId: `pw_${encodeBase64Url(randomBytes(9))}`,
      code: generatePairingCode(randomBytes),
      role,
      createdAt: now,
      expiresAt: now + this.#ttlMs,
      wrongCodes: 0,
      status: { state: "open", expiresAt: now + this.#ttlMs },
    };
    this.#current = window;
    this.#latest = window;
    this.#remember(window);
    this.#emit();
    return this.#info(window);
  }

  /** The open window, if any. */
  current(): PairingWindowInfo | null {
    this.#expireIfDue();
    return this.#current ? this.#info(this.#current) : null;
  }

  hasOpenWindow(): boolean {
    return this.current() !== null;
  }

  cancel(windowId: string): boolean {
    this.#expireIfDue();
    if (!this.#current || this.#current.windowId !== windowId) return false;
    this.#close(this.#current, { state: "cancelled" });
    return true;
  }

  /**
   * Check a submitted code. On success the window is reserved for the caller,
   * who must call `complete` or `abort`; no second device can use it.
   */
  attempt(rawCode: string): PairingAttempt {
    if (!this.#attempts.tryRecord()) return { ok: false, error: "rate_limited" };
    this.#expireIfDue();
    const window = this.#current;
    if (!window) {
      const expired = this.#latest?.status.state === "expired";
      return { ok: false, error: expired ? "expired_code" : "invalid_code" };
    }
    const code = normalizePairingCode(rawCode) ?? "";
    const enc = new TextEncoder();
    const match =
      code.length === window.code.length &&
      constantTimeEqual(enc.encode(code), enc.encode(window.code));
    if (!match) {
      window.wrongCodes += 1;
      if (window.wrongCodes >= this.#maxWrong) this.#close(window, { state: "invalidated" });
      return { ok: false, error: "invalid_code" };
    }
    // Reserve: the window is no longer open for anyone else.
    this.#current = null;
    return { ok: true, windowId: window.windowId, role: window.role };
  }

  /** The reserved window produced a device. */
  complete(windowId: string, deviceId: string): void {
    const window = this.#history.get(windowId);
    if (window) this.#close(window, { state: "paired", deviceId });
  }

  /** The reserved window could not produce a device (store failure); treat as cancelled. */
  abort(windowId: string): void {
    const window = this.#history.get(windowId);
    if (window) this.#close(window, { state: "cancelled" });
  }

  status(windowId: string): PairingStatus | null {
    this.#expireIfDue();
    return this.#history.get(windowId)?.status ?? null;
  }

  /** Resolves when the window leaves `open`, or with the current status after `timeoutMs`. */
  wait(windowId: string, timeoutMs: number): Promise<PairingStatus | null> {
    const status = this.status(windowId);
    if (!status || status.state !== "open") return Promise.resolve(status);
    return new Promise((resolve) => {
      const waiters = this.#waiters.get(windowId) ?? new Set();
      this.#waiters.set(windowId, waiters);
      const done = (s: PairingStatus) => {
        clearTimeout(timer);
        waiters.delete(done);
        resolve(s);
      };
      const remaining = Math.max(0, (status.expiresAt ?? 0) - this.#clock.now());
      const timer = setTimeout(
        () => {
          waiters.delete(done);
          resolve(this.status(windowId));
        },
        Math.min(timeoutMs, remaining + 10),
      );
      waiters.add(done);
    });
  }

  /** Expire the current window when due; true when it just expired. */
  #expireIfDue(): boolean {
    const window = this.#current;
    if (window && this.#clock.now() >= window.expiresAt) {
      this.#close(window, { state: "expired" });
      return true;
    }
    return false;
  }

  #close(window: Window, status: PairingStatus): void {
    if (window.status.state !== "open") return;
    window.status = status;
    if (this.#current === window) this.#current = null;
    const waiters = this.#waiters.get(window.windowId);
    this.#waiters.delete(window.windowId);
    for (const w of waiters ?? []) w(status);
    this.#emit();
  }

  #remember(window: Window): void {
    this.#history.set(window.windowId, window);
    while (this.#history.size > HISTORY_LIMIT) {
      const oldest = this.#history.keys().next().value as string;
      this.#history.delete(oldest);
    }
  }

  #info(window: Window): PairingWindowInfo {
    return {
      windowId: window.windowId,
      code: window.code,
      role: window.role,
      createdAt: window.createdAt,
      expiresAt: window.expiresAt,
    };
  }

  #emit(): void {
    for (const l of this.#listeners) l();
  }
}
