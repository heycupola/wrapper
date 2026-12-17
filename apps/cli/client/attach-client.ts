import { createLogger } from "@repo/logger";
import { encodeMessage, parseMessage, type SessionId, type WrapperMessage } from "@repo/protocol";
import { stripTerminalResponses } from "../shell/terminal-responses";

const log = createLogger("attach-client");

// WebSocket client used by both `wrapper attach` and the host's own terminal.

export interface AttachClientOptions {
  url: string;
  stdin?: NodeJS.ReadStream;
  stdout?: NodeJS.WriteStream;
  initialSize?: { cols: number; rows: number };
  connectRetries?: number;
  connectRetryDelayMs?: number;
  interceptStdin?: (chunk: string) => string | null;
  /** Whether this viewer may type. Defaults to true; updated by `viewer.caps`. */
  canInput?: boolean;
  onCanInputChange?: (canInput: boolean) => void;
  /** Reports connection state for HUD/status feedback. */
  onStatusChange?: (status: AttachStatus) => void;
  /** Called after remote output writes an OSC window-title sequence. */
  onTerminalTitle?: () => void;
}

export type AttachStatus = "connecting" | "connected" | "closed";

export interface AttachResult {
  sessionId: SessionId | null;
  exitCode: number | null;
  reason: "session_closed" | "socket_closed" | "user_aborted" | "error";
  error?: Error;
}

export interface AttachClientHandle {
  done: Promise<AttachResult>;
  detach: () => Promise<AttachResult>;
  /** Send raw bytes to the session as input (used to forward stray keystrokes). */
  forwardInput: (data: string) => void;
}

const ABORTED_REASON = "user_aborted" as const;

export function startAttachClient(opts: AttachClientOptions): AttachClientHandle {
  const stdin = opts.stdin ?? process.stdin;
  const stdout = opts.stdout ?? process.stdout;
  const maxAttempts = Math.max(1, opts.connectRetries ?? 1);
  const retryDelayMs = Math.max(0, opts.connectRetryDelayMs ?? 100);

  let sessionId: SessionId | null = null;
  let exitCode: number | null = null;
  let reason: AttachResult["reason"] = "socket_closed";
  let lastError: Error | undefined;
  let titleSequenceTail = "";
  let resolveDone: (result: AttachResult) => void;

  const done = new Promise<AttachResult>((resolve) => {
    resolveDone = resolve;
  });

  let attempts = 1;
  let rawModeEnabled = false;
  let ioAttached = false;
  let finalized = false;
  let status: AttachStatus = "connecting";
  let canInput = opts.canInput ?? true;

  const reportStatus = (next: AttachStatus): void => {
    if (status === next) return;
    status = next;
    opts.onStatusChange?.(next);
  };
  opts.onStatusChange?.(status);

  // `stdin.isTTY` can be unreliable under bun run, so check setRawMode directly.
  const canRawMode = typeof stdin.setRawMode === "function";

  const enableRawMode = (): void => {
    if (rawModeEnabled || !canRawMode) return;
    try {
      stdin.setRawMode(true);
      rawModeEnabled = true;
    } catch (err) {
      log.warn("could not enable raw mode", { error: (err as Error).message });
    }
  };

  const disableRawMode = (): void => {
    if (!rawModeEnabled) return;
    try {
      stdin.setRawMode(false);
    } catch {
      // stdin may already be detached
    }
    rawModeEnabled = false;
  };

  const isOpen = (): boolean => ws.readyState === WebSocket.OPEN;

  const onStdin = (chunk: Buffer | string): void => {
    if (!sessionId || !isOpen()) return;
    const raw = typeof chunk === "string" ? chunk : chunk.toString("utf8");
    // Drop terminal query responses to avoid echo-looping them back into PTY.
    const cleaned = stripTerminalResponses(raw);
    if (cleaned.length === 0) return;
    // Optional prefix-interceptor hook (used by shell-host).
    const passthrough = opts.interceptStdin ? opts.interceptStdin(cleaned) : cleaned;
    if (passthrough === null || passthrough.length === 0) return;
    if (!canInput) return;
    send({ type: "input", sessionId, data: passthrough });
  };

  const onResize = (): void => {
    if (!sessionId || !isOpen()) return;
    send({
      type: "resize",
      sessionId,
      size: { cols: stdout.columns ?? 80, rows: stdout.rows ?? 24 },
    });
  };

  const attachIO = (): void => {
    if (ioAttached) return;
    ioAttached = true;
    enableRawMode();
    stdin.on("data", onStdin);
    stdout.on("resize", onResize);
    if (canRawMode) stdin.resume();
  };

  const detachIO = (): void => {
    if (!ioAttached) return;
    ioAttached = false;
    stdin.off("data", onStdin);
    stdout.off("resize", onResize);
    if (canRawMode) stdin.pause();
    disableRawMode();
  };

  const finalize = (): AttachResult => {
    if (finalized) {
      return { sessionId, exitCode, reason, error: lastError };
    }
    finalized = true;
    reportStatus("closed");
    detachIO();
    closeSocket(ws);
    const result: AttachResult = { sessionId, exitCode, reason, error: lastError };
    resolveDone(result);
    return result;
  };

  function connect(): WebSocket {
    const socket = new WebSocket(opts.url);
    socket.binaryType = "arraybuffer";
    socket.addEventListener("open", () => {
      log.debug("socket connected", { attempt: attempts });
      reportStatus("connected");
      attachIO();
    });
    socket.addEventListener("message", (event) => {
      const msg = parseMessage(event.data as string | ArrayBuffer);
      if (!msg) {
        log.warn("dropping unparseable message from host");
        return;
      }
      handleHostMessage(msg);
    });
    socket.addEventListener("close", () => {
      // Retry during the initial connect window only.
      if (!ioAttached && attempts < maxAttempts && !finalized) {
        attempts += 1;
        log.debug("retrying connect", { attempt: attempts, maxAttempts });
        setTimeout(() => {
          if (finalized) return;
          ws = connect();
        }, retryDelayMs);
        return;
      }
      log.debug("socket closed");
      finalize();
    });
    socket.addEventListener("error", (event) => {
      const message = (event as { message?: string }).message || "unknown";
      if (!ioAttached && attempts < maxAttempts) {
        log.debug("connect attempt failed, will retry", { attempt: attempts, error: message });
        return;
      }
      lastError = new Error(`connection error: ${message}`);
      reason = "error";
      log.error("connection error", { error: lastError.message });
      finalize();
    });
    return socket;
  }

  let ws: WebSocket = connect();

  function handleHostMessage(msg: WrapperMessage): void {
    switch (msg.type) {
      case "session.opened":
        sessionId = msg.sessionId;
        log.debug("session attached", { sessionId, size: msg.size });
        if (opts.initialSize && sessionId) {
          // `initialSize` can predate slow startup work, and resizes before
          // this point were dropped (no sessionId yet); report the live size.
          const live =
            stdout.columns && stdout.rows ? { cols: stdout.columns, rows: stdout.rows } : null;
          send({ type: "resize", sessionId, size: live ?? opts.initialSize });
        }
        break;
      case "output":
        stdout.write(msg.data);
        // Shell prompts and TUIs often set OSC 0/1/2 titles. Repaint Wrapper's
        // session HUD after those sequences so it stays persistent without
        // filtering or altering the actual PTY output. Keep a short tail so a
        // sequence split across protocol frames is still detected.
        {
          const titleScan = titleSequenceTail + msg.data;
          titleSequenceTail = titleScan.slice(-8);
          const osc = "\u001B]";
          if (
            titleScan.includes(`${osc}0;`) ||
            titleScan.includes(`${osc}1;`) ||
            titleScan.includes(`${osc}2;`)
          ) {
            opts.onTerminalTitle?.();
          }
        }
        break;
      case "session.closed":
        exitCode = msg.exitCode;
        reason = "session_closed";
        log.debug("session ended remotely", { exitCode });
        // Complete the attach flow now rather than waiting for the socket to
        // close, in case the socket lingers after the session ends.
        finalize();
        break;
      case "error":
        log.warn("host error", { code: msg.code, message: msg.message });
        break;
      case "viewer.caps":
        canInput = msg.canInput;
        opts.onCanInputChange?.(canInput);
        if (!canInput) {
          log.info("this viewer is watch-only");
        }
        break;
      default:
        break;
    }
  }

  function send(msg: WrapperMessage): void {
    if (!isOpen()) return;
    try {
      ws.send(encodeMessage(msg));
    } catch {
      // The close handler reports the disconnect.
    }
  }

  return {
    done,
    detach: async (): Promise<AttachResult> => {
      if (!finalized) reason = ABORTED_REASON;
      return finalize();
    },
    forwardInput: (data: string): void => {
      if (!sessionId || !canInput) return;
      send({ type: "input", sessionId, data });
    },
  };
}

function closeSocket(socket: WebSocket): void {
  try {
    if (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING) {
      socket.close();
    }
  } catch {
    // already closed
  }
}
