import type { SessionId } from "@repo/protocol";
import { findSession, setSessionGuestInput, setSessionShared } from "../registry/sessions";

/**
 * Share controller: the only place the session host goes to change who can
 * reach its session.
 *
 * A share is a state change on the session's registry record (`shared`,
 * `guestInput`). The gateway reads that record to decide which sessions paired
 * devices may open and whether view-only devices may type (GATEWAY.md
 * sections 7 and 8). Starting the gateway and pairing will hook in here, which
 * is why every mutation is async and returns the resulting status: callers
 * should present whatever `ShareStatus` says rather than assume an outcome.
 *
 * Nothing here writes to the terminal. Mutations run one at a time in call
 * order, so a quick share → unshare can never apply out of order.
 */

export interface ShareStatus {
  /** Paired devices may open this session. */
  shared: boolean;
  /** View-only devices may type. Always `false` while not shared. */
  guestInput: boolean;
}

export interface ShareSessionOptions {
  /** Let view-only devices type from the start. Default: watch only. */
  guestInput?: boolean;
}

/** Mark the session shared. Returns the status as recorded in the registry. */
export function shareSession(
  sessionId: SessionId,
  opts: ShareSessionOptions = {},
): Promise<ShareStatus> {
  return serial(() => {
    // Share first, then grant typing, so the gateway never sees a session
    // that allows guest typing before it is shared.
    setSessionShared(sessionId, true);
    if (opts.guestInput !== undefined) setSessionGuestInput(sessionId, opts.guestInput);
    return getShareStatus(sessionId);
  });
}

/** Stop sharing. Also turns guest typing off. */
export function unshareSession(sessionId: SessionId): Promise<ShareStatus> {
  return serial(() => {
    setSessionShared(sessionId, false);
    return getShareStatus(sessionId);
  });
}

/** Allow or deny typing from view-only devices. No effect while not shared. */
export function setGuestInput(sessionId: SessionId, enabled: boolean): Promise<ShareStatus> {
  return serial(() => {
    if (getShareStatus(sessionId).shared) setSessionGuestInput(sessionId, enabled);
    return getShareStatus(sessionId);
  });
}

/** Current status read from the registry. An unknown session is not shared. */
export function getShareStatus(sessionId: SessionId): ShareStatus {
  const record = findSession(sessionId);
  const shared = record?.shared === true;
  return { shared, guestInput: shared && record?.guestInput === true };
}

/** One-line, human-readable summary for status displays. */
export function describeShareStatus(status: ShareStatus): string {
  if (!status.shared) return "not shared";
  return status.guestInput
    ? "shared with paired devices, guest typing on"
    : "shared with paired devices, guests watch only";
}

let tail: Promise<unknown> = Promise.resolve();

function serial<T>(op: () => T | Promise<T>): Promise<T> {
  const run = tail.then(op, op);
  tail = run.catch(() => {});
  return run;
}
