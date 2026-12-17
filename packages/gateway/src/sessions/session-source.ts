/**
 * Where the gateway learns which sessions are shared. The CLI's registry
 * file is one implementation; tests and the dev harness can provide others.
 */
export interface SharedSession {
  id: string;
  /** Loopback port of the session host's WebSocket server. */
  port: number;
  /** `?token=` secret for the loopback server. Never sent to devices. */
  localToken?: string;
  cwd: string;
  shell: string;
  label?: string;
  createdAt: string;
  /** Viewers may type (section 8). */
  guestInput: boolean;
}

export type SessionChange =
  | { type: "added"; session: SharedSession }
  /** Still shared; something visible changed (e.g. `guestInput`, label). */
  | { type: "updated"; session: SharedSession; previous: SharedSession }
  /** Record still exists but `shared` is no longer true: close with 4011. */
  | { type: "unshared"; sessionId: string }
  /** Record gone or its process died: close with 4001. */
  | { type: "ended"; sessionId: string };

export interface SessionSource {
  /** Currently shared sessions. */
  list(): SharedSession[];
  /** Batched changes, delivered in order. Returns an unsubscribe function. */
  subscribe(listener: (changes: SessionChange[]) => void): () => void;
  close(): void;
}

/** `title` per section 4.2: the label, else the basename of the shell or command. */
export function sessionTitle(session: Pick<SharedSession, "label" | "shell">): string {
  if (session.label && session.label.trim().length > 0) return session.label.slice(0, 256);
  const shell = session.shell.trim();
  const command = shell.split(/\s+/)[0] ?? shell;
  const base = command.split("/").pop() ?? command;
  return (base || "shell").slice(0, 256);
}

/**
 * Diff two snapshots of the registry. `previous`/`next` map id to the record
 * and whether it is shared; records absent from `next` count as ended.
 * A changed port means a different host process: reported as ended + added
 * so attached channels close instead of silently pointing elsewhere.
 */
export function diffSessions(
  previous: Map<string, { shared: boolean; session: SharedSession }>,
  next: Map<string, { shared: boolean; session: SharedSession }>,
): SessionChange[] {
  const changes: SessionChange[] = [];
  for (const [id, before] of previous) {
    if (!before.shared) continue;
    const after = next.get(id);
    if (!after) {
      changes.push({ type: "ended", sessionId: id });
    } else if (!after.shared) {
      changes.push({ type: "unshared", sessionId: id });
    } else if (
      after.session.port !== before.session.port ||
      after.session.localToken !== before.session.localToken
    ) {
      changes.push({ type: "ended", sessionId: id });
      changes.push({ type: "added", session: after.session });
    } else if (!sameVisible(before.session, after.session)) {
      changes.push({ type: "updated", session: after.session, previous: before.session });
    }
  }
  for (const [id, after] of next) {
    if (!after.shared) continue;
    const before = previous.get(id);
    if (!before || !before.shared) changes.push({ type: "added", session: after.session });
  }
  return changes;
}

function sameVisible(a: SharedSession, b: SharedSession): boolean {
  return (
    a.guestInput === b.guestInput &&
    a.label === b.label &&
    a.shell === b.shell &&
    a.cwd === b.cwd &&
    a.createdAt === b.createdAt
  );
}

/** In-memory source for tests and the dev harness. */
export class StaticSessionSource implements SessionSource {
  #state = new Map<string, { shared: boolean; session: SharedSession }>();
  readonly #listeners = new Set<(changes: SessionChange[]) => void>();

  constructor(sessions: SharedSession[] = []) {
    for (const s of sessions) this.#state.set(s.id, { shared: true, session: { ...s } });
  }

  list(): SharedSession[] {
    return [...this.#state.values()].filter((e) => e.shared).map((e) => ({ ...e.session }));
  }

  subscribe(listener: (changes: SessionChange[]) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Replace the whole state; `shared: false` entries model unshared records. */
  set(entries: Array<{ shared: boolean; session: SharedSession }>): void {
    const next = new Map(
      entries.map((e) => [e.session.id, { shared: e.shared, session: { ...e.session } }]),
    );
    const changes = diffSessions(this.#state, next);
    this.#state = next;
    if (changes.length > 0) for (const l of this.#listeners) l(changes);
  }

  close(): void {
    this.#listeners.clear();
  }
}
