import { afterAll, beforeEach, describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createSessionId } from "@repo/protocol";
import {
  findSession,
  registerSession,
  setSessionGuestInput,
  setSessionShared,
  type SessionRecord,
} from "../registry/sessions";
import { paths } from "../util/paths";

const previousStateHome = process.env.XDG_STATE_HOME;

beforeEach(() => {
  process.env.XDG_STATE_HOME = mkdtempSync(join(tmpdir(), "wrapper-registry-"));
});

afterAll(() => {
  if (previousStateHome === undefined) delete process.env.XDG_STATE_HOME;
  else process.env.XDG_STATE_HOME = previousStateHome;
});

function register(overrides: Partial<SessionRecord> = {}): SessionRecord {
  const record: SessionRecord = {
    id: createSessionId(),
    pid: process.pid,
    port: 40123,
    cwd: "/tmp",
    shell: "/bin/zsh",
    createdAt: new Date().toISOString(),
    shared: false,
    localToken: "secret-token",
    ...overrides,
  };
  registerSession(record);
  return record;
}

function onDisk(id: string): Record<string, unknown> | undefined {
  const file = JSON.parse(readFileSync(paths.sessionsRegistry(), "utf8")) as {
    sessions: Record<string, unknown>[];
  };
  return file.sessions.find((s) => s.id === id);
}

describe("session registry guest input", () => {
  test("new records have no guest input", () => {
    const record = register();
    expect(findSession(record.id)?.guestInput).toBeUndefined();
  });

  test("setSessionGuestInput persists the flag and keeps other fields", () => {
    const record = register({ shared: true });
    const updated = setSessionGuestInput(record.id, true);
    expect(updated?.guestInput).toBe(true);
    expect(onDisk(record.id)).toMatchObject({
      guestInput: true,
      shared: true,
      localToken: "secret-token",
      port: 40123,
    });

    setSessionGuestInput(record.id, false);
    expect(onDisk(record.id)?.guestInput).toBe(false);
  });

  test("unsharing resets guest input", () => {
    const record = register({ shared: true, guestInput: true });
    const updated = setSessionShared(record.id, false);
    expect(updated).toMatchObject({ shared: false, guestInput: false });
    expect(onDisk(record.id)).toMatchObject({ shared: false, guestInput: false });
  });

  test("sharing leaves guest input as it was", () => {
    const record = register();
    setSessionShared(record.id, true);
    expect(findSession(record.id)).toMatchObject({ shared: true });
    expect(findSession(record.id)?.guestInput).toBeUndefined();
  });

  test("updates to an unknown session return null and write nothing", () => {
    const record = register();
    const missing = createSessionId();
    expect(setSessionGuestInput(missing, true)).toBeNull();
    expect(setSessionShared(missing, true)).toBeNull();
    expect(onDisk(missing)).toBeUndefined();
    expect(onDisk(record.id)).toBeDefined();
  });
});
