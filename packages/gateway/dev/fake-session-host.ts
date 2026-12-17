/**
 * A tiny in-process stand-in for `wrapper shell-host`'s loopback server
 * (`apps/cli/server/local.ts`): `ws://127.0.0.1:<port>?token=<token>`, JSON
 * text frames. On connect it sends `session.opened`, then the replay buffer;
 * `input` goes to a scripted echo terminal. Used by tests and the dev harness.
 */
import type { ServerWebSocket } from "bun";
import { mkdirSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import {
  createSessionId,
  encodeMessage,
  parseMessage,
  replayOutputMessages,
  type TerminalSize,
  type WrapperMessage,
} from "@repo/protocol";

export interface FakeSessionHostOptions {
  sessionId?: string;
  token?: string;
  /** Initial replay buffer. */
  replay?: string;
  size?: TerminalSize;
  /** Echo typed characters and answer each line. Default true. */
  echo?: boolean;
  prompt?: string;
}

export interface FakeSessionHost {
  readonly sessionId: string;
  readonly port: number;
  readonly token: string;
  /** Every valid frame received from clients, in order. */
  readonly received: WrapperMessage[];
  clientCount(): number;
  /** Broadcast output (also appended to the replay buffer). */
  output(data: string): void;
  /** Broadcast `session.closed` and close clients with 4001, like a shell exit. */
  end(exitCode?: number | null): void;
  stop(): Promise<void>;
}

const MAX_REPLAY = 64 * 1024;

export function startFakeSessionHost(opts: FakeSessionHostOptions = {}): FakeSessionHost {
  const sessionId = opts.sessionId ?? createSessionId();
  const token = opts.token ?? crypto.randomUUID().replaceAll("-", "");
  const size = opts.size ?? { cols: 80, rows: 24 };
  const prompt = opts.prompt ?? "$ ";
  const echo = opts.echo ?? true;
  let replay = opts.replay ?? `Welcome to the fake session ${sessionId}.\r\n${prompt}`;
  let line = "";
  const clients = new Set<ServerWebSocket<unknown>>();
  const received: WrapperMessage[] = [];

  const broadcast = (msg: WrapperMessage) => {
    const payload = encodeMessage(msg);
    for (const ws of clients) ws.send(payload);
  };
  const output = (data: string) => {
    replay = (replay + data).slice(-MAX_REPLAY);
    broadcast({ type: "output", sessionId, data });
  };

  const server = Bun.serve({
    port: 0,
    hostname: "127.0.0.1",
    fetch(req, srv) {
      if (new URL(req.url).searchParams.get("token") !== token) {
        return new Response("Unauthorized", { status: 401 });
      }
      return srv.upgrade(req) ? undefined : new Response("Upgrade", { status: 426 });
    },
    websocket: {
      open(ws) {
        clients.add(ws);
        ws.send(encodeMessage({ type: "session.opened", sessionId, size }));
        for (const frame of replayOutputMessages({ sessionId, data: replay }))
          ws.send(encodeMessage(frame));
      },
      message(_ws, raw) {
        const msg = parseMessage(raw as string);
        if (!msg) return;
        received.push(msg);
        if (msg.type !== "input" || !echo) return;
        for (const ch of msg.data) {
          if (ch === "\r" || ch === "\n") {
            const typed = line;
            line = "";
            output(`\r\nyou typed: ${typed}\r\n${prompt}`);
          } else if (ch === "\u007f") {
            if (line.length > 0) {
              line = line.slice(0, -1);
              output("\b \b");
            }
          } else {
            line += ch;
            output(ch);
          }
        }
      },
      close(ws) {
        clients.delete(ws);
      },
    },
  });

  return {
    sessionId,
    port: server.port!,
    token,
    received,
    clientCount: () => clients.size,
    output,
    end(exitCode = 0) {
      broadcast({ type: "session.closed", sessionId, exitCode });
      for (const ws of clients) ws.close(4001, "session ended");
      clients.clear();
    },
    async stop() {
      for (const ws of clients) ws.close(1000);
      await Promise.race([server.stop(true), new Promise((r) => setTimeout(r, 250))]);
    },
  };
}

export interface RegistryRecord {
  id: string;
  pid: number;
  port: number;
  cwd: string;
  shell: string;
  label?: string;
  createdAt: string;
  shared: boolean;
  localToken?: string;
  guestInput?: boolean;
}

/** Write a CLI-format session registry atomically (mode 0600), as the CLI does. */
export function writeRegistry(path: string, sessions: RegistryRecord[]): void {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const tmp = join(dirname(path), `.sessions.${process.pid}.${Date.now()}.${Math.random()}.tmp`);
  writeFileSync(tmp, JSON.stringify({ version: 1, sessions }, null, 2), { mode: 0o600 });
  renameSync(tmp, path);
}

export function registryRecordFor(
  host: FakeSessionHost,
  overrides: Partial<RegistryRecord> = {},
): RegistryRecord {
  return {
    id: host.sessionId,
    pid: process.pid,
    port: host.port,
    cwd: process.cwd(),
    shell: "/bin/zsh",
    createdAt: new Date().toISOString(),
    shared: true,
    localToken: host.token,
    guestInput: false,
    ...overrides,
  };
}
