import { createLogger } from "@repo/logger";
import { createSessionId } from "@repo/protocol";
import { startAttachClient, type AttachClientHandle } from "../client/attach-client";
import { PtySession } from "../pty/session";
import { registerSession, unregisterSession } from "../registry/sessions";
import { startLocalServer, type LocalServerHandle } from "../server/local";
import {
  describeShareStatus,
  getShareStatus,
  setGuestInput,
  shareSession,
  unshareSession,
  type ShareStatus,
} from "../share/controller";
import { createDoorbellParser, scanDoorbell } from "../shell/doorbell";
import { PrefixFilter, type PrefixCommand } from "../shell/prefix";
import { env } from "../util/env";
import {
  bell,
  clearTitle,
  formatControlsHint,
  formatSessionHud,
  inlineMessage,
  notifyOS,
  setTitle,
} from "../util/feedback";
import { resolvePrefix } from "../util/prefix-config";
import { installShutdownHandlers, type ShutdownReason } from "../util/signals";

const log = createLogger("shell-host");

/**
 * Main host process for a wrapped shell session.
 *
 * Lifecycle: spawn the PTY, serve it on a loopback WebSocket, register it in
 * the session registry, then attach this terminal to it through the same
 * protocol any other viewer uses. Sharing goes through `share/controller.ts`;
 * this file only turns prefix keys into controller calls and shows the result.
 */

export interface ShellHostOptions {
  shell?: string;
  /** Spawn this argv instead of an interactive shell. */
  argv?: string[];
  port?: number;
  /** Share as soon as the host is up (`wrapper share`, `--share`). */
  shareOnStart?: boolean;
  /** Shares from this host start with guest typing on. Default: watch only. */
  writableOnStart?: boolean;
}

const SIGINT_EXIT = 130;
const SIGTERM_EXIT = 143;
/** Participant id of the host's own terminal in `PtySession` size consensus. */
const HOST_TERMINAL_PARTICIPANT = "host-terminal";
const DOORBELL_DEBOUNCE_MS = 30_000;
const OWNER_INPUT_GRACE_MS = 5_000;
const IDLE_POLL_MS = 250;

export async function runShellHost(opts: ShellHostOptions = {}): Promise<void> {
  const prefix = resolvePrefix();
  // Guard against recursive shell-host re-entry.
  if (process.env.WRAPPER_NESTING_GUARD === "1") {
    log.error("shell-host re-entry detected; refusing to spawn inner shell", {
      pid: process.pid,
    });
    process.stderr.write(
      "wrapper: nested shell-host detected; aborting to avoid a fork bomb. " +
        "Make sure wrapper install sets WRAPPER_WRAPPED=1 before exec.\n",
    );
    process.exit(2);
  }

  // ── PTY ──────────────────────────────────────────────────────────────────
  const sessionId = createSessionId();
  const sessionTag = sessionId.slice(0, 6);
  const localToken = createLocalToken();
  const initialSize = currentSize();

  const session = new PtySession({
    shell: opts.shell,
    argv: opts.argv,
    size: initialSize,
    env: {
      WRAPPER_WRAPPED: "1",
      WRAPPER_NESTING_GUARD: "1",
    },
  });

  session.on("error", (err) => {
    log.error("pty session error", { sessionId, error: err.message });
  });

  // PtySession reports spawn failure synchronously via state. Bail out before
  // any further setup so a failed spawn cannot hang the host process.
  if (session.status === "closed") {
    log.error("failed to start shell session", { sessionId });
    process.stderr.write("wrapper: failed to start shell session\n");
    process.exit(1);
  }

  // This terminal (or tmux pane) is where the PTY is actually painted, so it is
  // a permanent participant in the size consensus: viewers can shrink the PTY
  // but never grow it past what this display can hold. Registered here, before
  // the local attach socket, so an early viewer resize cannot slip past it.
  session.setParticipantSize(HOST_TERMINAL_PARTICIPANT, initialSize);
  const onHostTerminalResize = (): void => {
    session.setParticipantSize(HOST_TERMINAL_PARTICIPANT, currentSize());
  };
  process.stdout.on("resize", onHostTerminalResize);

  // ── Local server + registry ──────────────────────────────────────────────
  let server: LocalServerHandle;
  try {
    server = startLocalServer({
      port: opts.port ?? 0,
      sessionId,
      pty: session,
      token: localToken,
    });
  } catch (err) {
    log.error("failed to start local server", {
      port: opts.port,
      error: (err as Error).message,
    });
    session.kill();
    process.exit(1);
  }

  const resolvedShell =
    opts.argv && opts.argv.length > 0
      ? opts.argv.join(" ")
      : (opts.shell ?? process.env.SHELL ?? "/bin/bash");

  log.info("shell-host started", {
    sessionId,
    pid: session.pid,
    port: server.port,
    shell: resolvedShell,
  });

  registerSession({
    id: sessionId,
    pid: process.pid,
    port: server.port,
    cwd: process.cwd(),
    shell: resolvedShell,
    createdAt: new Date().toISOString(),
    shared: false,
    localToken,
  });

  // ── Feedback: title HUD, inline messages, desktop notifications ──────────
  let shuttingDown = false;
  /** Last share status the controller reported; drives the HUD. */
  let share: ShareStatus = { shared: false, guestInput: false };
  let lastOwnerInputAt = 0;
  const cancelOnShutdown = new Set<() => void>();

  function paintTitle(armed = false): void {
    if (!env.hudEnabled) return;
    setTitle(
      formatSessionHud({
        role: "host",
        sessionTag,
        status: share.shared ? "shared" : "local",
        guestAccess: share.shared ? (share.guestInput ? "rw" : "view") : undefined,
        armed,
      }),
    );
  }

  function announce(body: string): void {
    log.info(body);
    paintTitle();
    if (session.isIdle) inlineMessage(body);
    if (env.hudEnabled) notifyOS("wrapper", body);
  }

  /** Run `show` once the inner shell is at a prompt, so a TUI is never painted over. */
  function whenIdle(show: () => void, attempts: number, onGiveUp?: () => void): void {
    let tries = 0;
    let timer: ReturnType<typeof setTimeout>;
    const cancel = (): void => clearTimeout(timer);
    const tick = (): void => {
      cancelOnShutdown.delete(cancel);
      if (shuttingDown) return;
      if (session.isIdle) return show();
      tries += 1;
      if (tries >= attempts) return onGiveUp?.();
      schedule(IDLE_POLL_MS);
    };
    const schedule = (ms: number): void => {
      timer = setTimeout(tick, ms);
      timer.unref?.();
      cancelOnShutdown.add(cancel);
    };
    schedule(2 * IDLE_POLL_MS);
  }

  // ── Doorbell: a real BEL from the wrapped program becomes a desktop alert ─
  const doorbell = createDoorbellParser();
  let lastDoorbellAt = 0;
  session.on("data", (chunk) => {
    if (!env.notifyEnabled) return;
    if (!scanDoorbell(chunk, doorbell)) return;
    const now = Date.now();
    if (now - lastOwnerInputAt < OWNER_INPUT_GRACE_MS) return;
    if (now - lastDoorbellAt < DOORBELL_DEBOUNCE_MS) return;
    lastDoorbellAt = now;
    notifyOS("wrapper", `Session ${sessionTag} needs you.`);
  });

  // ── Sharing ──────────────────────────────────────────────────────────────
  const writable = Boolean(opts.writableOnStart);

  function typingHint(status: ShareStatus): string {
    return status.guestInput
      ? `view-only devices can type · ${prefix.label} then w to stop`
      : `view-only devices watch only · ${prefix.label} then w to allow typing`;
  }

  function shareMessage(status: ShareStatus): string {
    return status.shared
      ? `session shared with paired devices · ${typingHint(status)}`
      : "could not share this session; see `wrapper logs`";
  }

  /** Apply a controller call, then report its outcome with `present`. */
  async function updateShare(
    op: Promise<ShareStatus>,
    present: (next: ShareStatus) => void,
  ): Promise<void> {
    let next: ShareStatus;
    try {
      next = await op;
    } catch (err) {
      log.warn("share update failed", { error: (err as Error).message });
      next = getShareStatus(sessionId);
    }
    if (shuttingDown) return;
    share = next;
    present(next);
  }

  const handlePrefixCommand = (cmd: PrefixCommand): void => {
    switch (cmd) {
      case "share":
        if (share.shared) return announce("already shared");
        void updateShare(shareSession(sessionId, { guestInput: writable }), (next) =>
          announce(shareMessage(next)),
        );
        break;
      case "unshare":
        if (!share.shared) return announce("not currently shared");
        void updateShare(unshareSession(sessionId), (next) =>
          announce(next.shared ? "could not unshare; see `wrapper logs`" : "session unshared"),
        );
        break;
      case "typing": {
        if (!share.shared) return announce("share first, then allow typing");
        const enabled = !share.guestInput;
        void updateShare(setGuestInput(sessionId, enabled), (next) =>
          announce(
            next.shared && next.guestInput === enabled
              ? typingHint(next)
              : "could not change guest typing; see `wrapper logs`",
          ),
        );
        break;
      }
      case "status":
        share = getShareStatus(sessionId);
        announce(`id=${sessionTag} port=${server.port} ${describeShareStatus(share)}`);
        break;
      case "detach":
        announce("this terminal owns the session — type `exit` to end it");
        break;
    }
  };

  // ── This terminal: prefix keys, then the same attach path any viewer uses ─
  const prefixFilter = new PrefixFilter({
    prefix: prefix.byte,
    onCommand: handlePrefixCommand,
    onForward: (data) => {
      lastOwnerInputAt = Date.now();
      session.write(data);
    },
    onArmedChange: (armed) => {
      paintTitle(armed);
      if (armed && env.hudEnabled) bell();
    },
  });
  paintTitle();

  const attach: AttachClientHandle = startAttachClient({
    url: `ws://127.0.0.1:${server.port}?token=${localToken}`,
    initialSize,
    connectRetries: 20,
    connectRetryDelayMs: 50,
    interceptStdin: (chunk) => {
      const passthrough = prefixFilter.process(chunk);
      if (passthrough.length > 0) lastOwnerInputAt = Date.now();
      return passthrough;
    },
    onTerminalTitle: () => paintTitle(),
  });

  // Discovery hint, printed once the shell reaches an idle prompt so a slow
  // startup or a full-screen TUI is never corrupted.
  whenIdle(() => {
    inlineMessage(formatControlsHint("host", prefix.label));
    paintTitle();
  }, 20);

  if (opts.shareOnStart) {
    void updateShare(shareSession(sessionId, { guestInput: writable }), (next) => {
      paintTitle();
      whenIdle(
        () => inlineMessage(shareMessage(next)),
        120,
        () => notifyOS("wrapper", shareMessage(next)),
      );
    });
  }

  // ── Shutdown ─────────────────────────────────────────────────────────────
  const shutdown = async (reason: ShutdownReason): Promise<number> => {
    if (shuttingDown) return 0;
    shuttingDown = true;
    log.debug("shell-host shutting down", { sessionId, reason });
    for (const cancel of cancelOnShutdown) cancel();
    if (env.hudEnabled) clearTitle();
    process.stdout.off("resize", onHostTerminalResize);
    await attach.detach();
    await server.stop();
    session.kill();
    unregisterSession(sessionId);
    return reason === "SIGINT" ? SIGINT_EXIT : reason === "SIGTERM" ? SIGTERM_EXIT : 0;
  };

  const signals = installShutdownHandlers({
    onShutdown: async (reason) => {
      const code = await shutdown(reason);
      process.exit(code);
    },
  });

  const exitCode = await waitForExit(session);
  signals.dispose();
  await shutdown("exit");

  log.info("shell-host ended", { sessionId, exitCode });
  process.exit(exitCode ?? 0);
}

/** 256-bit hex secret gating connections to the local WebSocket server. */
function createLocalToken(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

function currentSize(): { cols: number; rows: number } {
  return {
    cols: process.stdout.columns ?? 80,
    rows: process.stdout.rows ?? 24,
  };
}

function waitForExit(session: PtySession): Promise<number | null> {
  return new Promise((resolve) => {
    // Guard against a session that already exited during setup, otherwise the
    // late `once("exit")` listener would never fire and the host would hang.
    if (session.status === "closed") {
      resolve(session.lastExitCode);
      return;
    }
    session.once("exit", (code) => resolve(code));
  });
}
