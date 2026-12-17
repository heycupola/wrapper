import { watch, type FSWatcher } from "node:fs";
import { dirname } from "node:path";
import { SessionIdSchema } from "@repo/protocol";
import { z } from "zod";
import { readSecureFile } from "../store/secure-files";
import { errorMessage, isPidAlive, silentLogger, type GatewayLogger } from "../util/runtime";
import {
  diffSessions,
  type SessionChange,
  type SessionSource,
  type SharedSession,
} from "./session-source";

/**
 * One record of the CLI session registry (`apps/cli/registry/sessions.ts`):
 * `{ version: 1, sessions: [{ id, pid, port, cwd, shell, label?, createdAt,
 * shared, localToken?, guestInput? }] }`. Validated field by field; invalid
 * records are skipped so one bad entry cannot hide the rest.
 */
const RegistryRecordSchema = z.object({
  id: SessionIdSchema,
  pid: z.number().int().positive(),
  port: z.number().int().min(1).max(65_535),
  cwd: z.string().max(4096),
  shell: z.string().max(1024),
  label: z.string().max(256).optional(),
  createdAt: z.string().max(64),
  shared: z.unknown(),
  localToken: z.string().min(1).max(512).optional(),
  guestInput: z.unknown().optional(),
});

export interface RegistrySessionSourceOptions {
  /** Path of `sessions.json`. */
  path: string;
  logger?: GatewayLogger;
  /** Fallback poll interval; also catches host processes that die without a file change. */
  pollIntervalMs?: number;
  /** Injected for tests. */
  isPidAlive?: (pid: number) => boolean;
}

type Snapshot = Map<string, { shared: boolean; session: SharedSession }>;

/**
 * Reads the registry, watching its directory (the CLI replaces the file by
 * rename, which a file watch would miss) with polling as a fallback.
 * A record is exposed only while `shared === true` and its pid is alive.
 */
export class RegistrySessionSource implements SessionSource {
  readonly #path: string;
  readonly #log: GatewayLogger;
  readonly #alive: (pid: number) => boolean;
  readonly #listeners = new Set<(changes: SessionChange[]) => void>();
  #snapshot: Snapshot;
  #watcher: FSWatcher | null = null;
  #poll: ReturnType<typeof setInterval> | null = null;
  #debounce: ReturnType<typeof setTimeout> | null = null;
  #closed = false;

  constructor(opts: RegistrySessionSourceOptions) {
    this.#path = opts.path;
    this.#log = opts.logger ?? silentLogger;
    this.#alive = opts.isPidAlive ?? isPidAlive;
    this.#snapshot = this.#read();
    this.#poll = setInterval(() => this.refresh(), opts.pollIntervalMs ?? 1000);
    this.#poll.unref?.();
    try {
      // Any event in the directory triggers a debounced re-read; filtering by
      // name is unreliable across platforms (macOS may report null names).
      this.#watcher = watch(dirname(this.#path), { persistent: false }, () =>
        this.#scheduleRefresh(),
      );
      this.#watcher.on("error", () => {
        this.#watcher?.close();
        this.#watcher = null;
      });
    } catch (err) {
      this.#log.debug("registry watch unavailable; polling only", { error: errorMessage(err) });
    }
  }

  list(): SharedSession[] {
    return [...this.#snapshot.values()].filter((e) => e.shared).map((e) => ({ ...e.session }));
  }

  subscribe(listener: (changes: SessionChange[]) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Re-read now. Public so tests and the gateway can force a check. */
  refresh(): void {
    if (this.#closed) return;
    const next = this.#read();
    const changes = diffSessions(this.#snapshot, next);
    this.#snapshot = next;
    if (changes.length === 0) return;
    for (const listener of this.#listeners) {
      try {
        listener(changes);
      } catch (err) {
        this.#log.error("session listener failed", { error: errorMessage(err) });
      }
    }
  }

  close(): void {
    this.#closed = true;
    this.#watcher?.close();
    if (this.#poll) clearInterval(this.#poll);
    if (this.#debounce) clearTimeout(this.#debounce);
    this.#listeners.clear();
  }

  #scheduleRefresh(): void {
    if (this.#debounce) return;
    this.#debounce = setTimeout(() => {
      this.#debounce = null;
      this.refresh();
    }, 25);
  }

  /**
   * A missing, unreadable, foreign-owned or malformed registry reads as
   * empty: fail closed, nothing is exposed.
   */
  #read(): Snapshot {
    const snapshot: Snapshot = new Map();
    const read = readSecureFile(this.#path);
    if (read.kind !== "ok") {
      if (read.kind === "error")
        this.#log.warn("registry unreadable", { error: read.error.message });
      return snapshot;
    }
    if (read.text.length === 0) return snapshot;
    let json: unknown;
    try {
      json = JSON.parse(read.text);
    } catch {
      // A torn read is impossible (atomic rename), so this is a broken file.
      this.#log.warn("registry is not valid JSON");
      return snapshot;
    }
    const sessions = (json as { sessions?: unknown } | null)?.sessions;
    if (!Array.isArray(sessions)) return snapshot;
    for (const item of sessions.slice(0, 1024)) {
      const parsed = RegistryRecordSchema.safeParse(item);
      if (!parsed.success) continue;
      const r = parsed.data;
      if (snapshot.has(r.id) || !this.#alive(r.pid)) continue;
      snapshot.set(r.id, {
        shared: r.shared === true,
        session: {
          id: r.id,
          port: r.port,
          ...(r.localToken ? { localToken: r.localToken } : {}),
          cwd: r.cwd,
          shell: r.shell,
          ...(r.label ? { label: r.label } : {}),
          createdAt: r.createdAt,
          guestInput: r.guestInput === true,
        },
      });
    }
    return snapshot;
  }
}
