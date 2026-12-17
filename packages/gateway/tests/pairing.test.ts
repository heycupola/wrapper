import { describe, expect, test } from "bun:test";
import { PairingManager } from "../src/pairing/pairing-manager";
import { SlidingWindowLimiter } from "../src/pairing/rate-limit";

function clock(start = 0) {
  return {
    t: start,
    now() {
      return this.t;
    },
  };
}

describe("sliding window limiter", () => {
  test("allows `limit` events per window and recovers", () => {
    const c = clock();
    const l = new SlidingWindowLimiter(3, 1000, c);
    expect([l.tryRecord(), l.tryRecord(), l.tryRecord(), l.tryRecord()]).toEqual([
      true,
      true,
      true,
      false,
    ]);
    c.t = 999;
    expect(l.isLimited()).toBe(true);
    c.t = 1001;
    expect(l.tryRecord()).toBe(true);
  });
});

describe("pairing manager", () => {
  test("window is single use and matching ignores case, dashes and spaces", () => {
    const m = new PairingManager({ clock: clock() });
    const w = m.open("owner");
    expect(w.code).toMatch(/^[0-9A-HJKMNP-TV-Z]{8}$/);
    const typed = ` ${w.code.slice(0, 4).toLowerCase()}-${w.code.slice(4)} `;
    const ok = m.attempt(typed);
    expect(ok).toEqual({ ok: true, windowId: w.windowId, role: "owner" });
    expect(m.hasOpenWindow()).toBe(false);
    m.complete(w.windowId, "dev_x");
    expect(m.status(w.windowId)).toEqual({ state: "paired", deviceId: "dev_x" });
    expect(m.attempt(w.code)).toEqual({ ok: false, error: "invalid_code" });
  });

  test("carries the role", () => {
    const m = new PairingManager({ clock: clock() });
    const w = m.open("viewer");
    expect(m.attempt(w.code)).toMatchObject({ ok: true, role: "viewer" });
  });

  test("expires after the TTL and reports expired_code", () => {
    const c = clock();
    const m = new PairingManager({ clock: c, ttlMs: 1000 });
    const w = m.open("owner");
    c.t = 1000;
    expect(m.attempt(w.code)).toEqual({ ok: false, error: "expired_code" });
    expect(m.status(w.windowId)).toEqual({ state: "expired" });
  });

  test("5 wrong codes invalidate the window", () => {
    const m = new PairingManager({ clock: clock() });
    const w = m.open("owner");
    for (let i = 0; i < 4; i++) expect(m.attempt("00000000").ok).toBe(false);
    expect(m.hasOpenWindow()).toBe(true);
    expect(m.attempt("garbage")).toEqual({ ok: false, error: "invalid_code" });
    expect(m.status(w.windowId)).toEqual({ state: "invalidated" });
    expect(m.attempt(w.code)).toEqual({ ok: false, error: "invalid_code" });
  });

  test("global attempt rate limit, including attempts with no window", () => {
    const c = clock();
    const m = new PairingManager({ clock: c, maxWrongCodes: 100 });
    for (let i = 0; i < 10; i++)
      expect(m.attempt("00000000")).toEqual({ ok: false, error: "invalid_code" });
    const w = m.open("owner");
    expect(m.attempt(w.code)).toEqual({ ok: false, error: "rate_limited" });
    c.t += 60_001;
    expect(m.attempt(w.code).ok).toBe(true);
  });

  test("opening a new window cancels the previous one", () => {
    const m = new PairingManager({ clock: clock() });
    const a = m.open("owner");
    const b = m.open("viewer");
    expect(m.status(a.windowId)).toEqual({ state: "cancelled" });
    expect(m.attempt(a.code === b.code ? "ZZZZZZZZ" : a.code).ok).toBe(false);
    expect(m.cancel(b.windowId)).toBe(true);
    expect(m.hasOpenWindow()).toBe(false);
  });

  test("wait resolves on completion and on timeout", async () => {
    const m = new PairingManager();
    const w = m.open("owner");
    const waiting = m.wait(w.windowId, 5000);
    const attempt = m.attempt(w.code);
    expect(attempt.ok).toBe(true);
    m.complete(w.windowId, "dev_y");
    expect(await waiting).toEqual({ state: "paired", deviceId: "dev_y" });

    const w2 = m.open("owner");
    expect(await m.wait(w2.windowId, 20)).toMatchObject({ state: "open" });
    expect(await m.wait("pw_unknown", 20)).toBeNull();
  });
});
