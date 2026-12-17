import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createSessionId, type SessionId } from "@repo/protocol";
import { findSession, registerSession } from "../registry/sessions";
import {
  describeShareStatus,
  getShareStatus,
  setGuestInput,
  shareSession,
  unshareSession,
} from "../share/controller";

const previousStateHome = process.env.XDG_STATE_HOME;

beforeEach(() => {
  process.env.XDG_STATE_HOME = mkdtempSync(join(tmpdir(), "wrapper-share-"));
});

afterAll(() => {
  if (previousStateHome === undefined) delete process.env.XDG_STATE_HOME;
  else process.env.XDG_STATE_HOME = previousStateHome;
});

function register(): SessionId {
  const id = createSessionId();
  registerSession({
    id,
    pid: process.pid,
    port: 40123,
    cwd: "/tmp",
    shell: "/bin/zsh",
    createdAt: new Date().toISOString(),
    shared: false,
    localToken: "secret-token",
  });
  return id;
}

describe("share controller", () => {
  test("share and unshare update the registry", async () => {
    const id = register();
    expect(getShareStatus(id)).toEqual({ shared: false, guestInput: false });

    expect(await shareSession(id)).toEqual({ shared: true, guestInput: false });
    expect(findSession(id)?.shared).toBe(true);

    expect(await unshareSession(id)).toEqual({ shared: false, guestInput: false });
    expect(findSession(id)).toMatchObject({ shared: false, localToken: "secret-token" });
  });

  test("share can allow guest typing from the start", async () => {
    const id = register();
    expect(await shareSession(id, { guestInput: true })).toEqual({
      shared: true,
      guestInput: true,
    });
    expect(findSession(id)?.guestInput).toBe(true);
  });

  test("guest typing toggles while shared and resets on unshare", async () => {
    const id = register();
    await shareSession(id);
    expect(await setGuestInput(id, true)).toEqual({ shared: true, guestInput: true });
    expect(await setGuestInput(id, false)).toEqual({ shared: true, guestInput: false });
    await setGuestInput(id, true);
    await unshareSession(id);
    expect(findSession(id)?.guestInput).toBe(false);
  });

  test("guest typing cannot be turned on while not shared", async () => {
    const id = register();
    expect(await setGuestInput(id, true)).toEqual({ shared: false, guestInput: false });
    expect(findSession(id)?.guestInput).toBeUndefined();
  });

  test("calls apply in the order they were made", async () => {
    const id = register();
    const results = await Promise.all([
      shareSession(id),
      setGuestInput(id, true),
      unshareSession(id),
    ]);
    expect(results).toEqual([
      { shared: true, guestInput: false },
      { shared: true, guestInput: true },
      { shared: false, guestInput: false },
    ]);
  });

  test("an unknown session reports not shared", async () => {
    const id = createSessionId();
    expect(await shareSession(id)).toEqual({ shared: false, guestInput: false });
    expect(findSession(id)).toBeNull();
  });

  test("describes status without promising codes or links", () => {
    expect(describeShareStatus({ shared: false, guestInput: false })).toBe("not shared");
    expect(describeShareStatus({ shared: true, guestInput: false })).toContain("watch only");
    expect(describeShareStatus({ shared: true, guestInput: true })).toContain("typing on");
  });
});
