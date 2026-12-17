import type { Clock } from "../util/runtime";

/**
 * Sliding-window counter. Limits in the spec are global (not per source
 * address) on purpose: behind the tunnel every request comes from 127.0.0.1,
 * and on a LAN addresses are trivially spoofable anyway.
 */
export class SlidingWindowLimiter {
  #events: number[] = [];

  constructor(
    private readonly limit: number,
    private readonly windowMs: number,
    private readonly clock: Clock,
  ) {}

  #prune(): void {
    const cutoff = this.clock.now() - this.windowMs;
    while (this.#events.length > 0 && this.#events[0]! <= cutoff) this.#events.shift();
  }

  /** True when another event would exceed the limit. */
  isLimited(): boolean {
    this.#prune();
    return this.#events.length >= this.limit;
  }

  record(): void {
    this.#prune();
    this.#events.push(this.clock.now());
    // Never grows past the limit: older entries are irrelevant once limited.
    if (this.#events.length > this.limit) this.#events.shift();
  }

  /** Record and report whether the event was within the limit. */
  tryRecord(): boolean {
    if (this.isLimited()) return false;
    this.record();
    return true;
  }
}
