import type { Subprocess } from "bun";
import { errorMessage, silentLogger, type GatewayLogger } from "../util/runtime";

export type TunnelStatus = "off" | "starting" | "running" | "restarting" | "error";

export interface TunnelState {
  status: TunnelStatus;
  /** Public address (`wss://…`) while running. */
  url: string | null;
  /** Last failure, for `wrapper gateway status`. */
  error: string | null;
}

/**
 * Something that makes the local gateway port reachable from elsewhere.
 * Section 3 makes the tunnel untrusted: it carries only ciphertext, and the
 * gateway treats tunnelled requests (which arrive from 127.0.0.1) exactly
 * like any other.
 */
export interface TunnelProvider {
  readonly name: string;
  start(localPort: number): void;
  stop(): Promise<void>;
  state(): TunnelState;
  onChange(listener: (state: TunnelState) => void): () => void;
}

const QUICK_TUNNEL_URL = /https:\/\/([a-z0-9]+(?:-[a-z0-9]+)+)\.trycloudflare\.com/;
const REGISTERED = /Registered tunnel connection/i;
const MAX_LINE = 8192;

export interface CloudflareQuickTunnelOptions {
  /** Path of a verified cloudflared (see `resolveCloudflared`). */
  binaryPath: string;
  logger?: GatewayLogger;
  /** First restart delay; doubles up to `maxBackoffMs`. */
  initialBackoffMs?: number;
  maxBackoffMs?: number;
  /** A run at least this long resets the backoff. */
  stableAfterMs?: number;
  /** Report `running` this long after the URL appears even without a registration line. */
  registrationGraceMs?: number;
  /** Extra args (tests). */
  extraArgs?: string[];
}

/**
 * Cloudflare quick tunnel: `cloudflared tunnel --no-autoupdate --url
 * http://127.0.0.1:<port>`. No account; the random trycloudflare.com URL
 * lives as long as the process. Restarted with exponential backoff when it
 * dies; killed with SIGTERM then SIGKILL on stop and on process exit.
 */
export class CloudflareQuickTunnel implements TunnelProvider {
  readonly name = "cloudflare-quick";
  readonly #opts: Required<Omit<CloudflareQuickTunnelOptions, "logger" | "extraArgs">> & {
    extraArgs: string[];
  };
  readonly #log: GatewayLogger;
  readonly #listeners = new Set<(state: TunnelState) => void>();
  #state: TunnelState = { status: "off", url: null, error: null };
  #proc: Subprocess<"ignore", "pipe", "pipe"> | null = null;
  #port = 0;
  #wanted = false;
  #backoff: number;
  #restartTimer: ReturnType<typeof setTimeout> | null = null;
  #graceTimer: ReturnType<typeof setTimeout> | null = null;
  readonly #onExit = () => this.#proc?.kill("SIGKILL");

  constructor(opts: CloudflareQuickTunnelOptions) {
    this.#opts = {
      binaryPath: opts.binaryPath,
      initialBackoffMs: opts.initialBackoffMs ?? 1000,
      maxBackoffMs: opts.maxBackoffMs ?? 60_000,
      stableAfterMs: opts.stableAfterMs ?? 60_000,
      registrationGraceMs: opts.registrationGraceMs ?? 10_000,
      extraArgs: opts.extraArgs ?? [],
    };
    this.#log = opts.logger ?? silentLogger;
    this.#backoff = this.#opts.initialBackoffMs;
  }

  state(): TunnelState {
    return { ...this.#state };
  }

  onChange(listener: (state: TunnelState) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  start(localPort: number): void {
    if (this.#wanted) return;
    this.#wanted = true;
    this.#port = localPort;
    process.on("exit", this.#onExit);
    this.#spawn();
  }

  async stop(): Promise<void> {
    this.#wanted = false;
    process.off("exit", this.#onExit);
    if (this.#restartTimer) clearTimeout(this.#restartTimer);
    if (this.#graceTimer) clearTimeout(this.#graceTimer);
    this.#restartTimer = null;
    const proc = this.#proc;
    this.#proc = null;
    if (proc) {
      proc.kill("SIGTERM");
      const exited = await Promise.race([
        proc.exited.then(() => true),
        sleep(3000).then(() => false),
      ]);
      if (!exited) {
        proc.kill("SIGKILL");
        await Promise.race([proc.exited, sleep(1000)]);
      }
    }
    this.#set({ status: "off", url: null, error: null });
  }

  #set(state: TunnelState): void {
    const prev = this.#state;
    this.#state = state;
    if (prev.status === state.status && prev.url === state.url && prev.error === state.error)
      return;
    for (const l of this.#listeners) {
      try {
        l({ ...state });
      } catch (err) {
        this.#log.error("tunnel listener failed", { error: errorMessage(err) });
      }
    }
  }

  #spawn(): void {
    if (!this.#wanted) return;
    this.#set({
      status: this.#state.status === "off" ? "starting" : "restarting",
      url: null,
      error: this.#state.error,
    });
    const startedAt = Date.now();
    let proc: Subprocess<"ignore", "pipe", "pipe">;
    try {
      proc = Bun.spawn(
        [
          this.#opts.binaryPath,
          "tunnel",
          "--no-autoupdate",
          ...this.#opts.extraArgs,
          "--url",
          `http://127.0.0.1:${this.#port}`,
        ],
        { stdin: "ignore", stdout: "pipe", stderr: "pipe" },
      );
    } catch (err) {
      this.#scheduleRestart(`could not start cloudflared: ${errorMessage(err)}`, startedAt);
      return;
    }
    this.#proc = proc;
    let url: string | null = null;
    const onLine = (line: string) => {
      if (this.#proc !== proc) return;
      if (!url) {
        const match = QUICK_TUNNEL_URL.exec(line);
        if (match && match[1] !== "api") {
          url = `wss://${match[1]}.trycloudflare.com`;
          this.#graceTimer = setTimeout(
            () => this.#markRunning(proc, url!),
            this.#opts.registrationGraceMs,
          );
        }
      } else if (REGISTERED.test(line)) {
        this.#markRunning(proc, url);
      }
    };
    void readLines(proc.stdout, onLine);
    void readLines(proc.stderr, onLine);
    void proc.exited.then((code) => {
      if (this.#proc !== proc) return;
      this.#proc = null;
      if (this.#graceTimer) clearTimeout(this.#graceTimer);
      this.#scheduleRestart(`cloudflared exited with code ${code}`, startedAt);
    });
  }

  #markRunning(proc: Subprocess, url: string): void {
    if (this.#proc !== proc || this.#state.status === "running") return;
    if (this.#graceTimer) clearTimeout(this.#graceTimer);
    this.#log.info("tunnel up");
    this.#set({ status: "running", url, error: null });
  }

  #scheduleRestart(reason: string, startedAt: number): void {
    if (!this.#wanted) return;
    if (Date.now() - startedAt >= this.#opts.stableAfterMs)
      this.#backoff = this.#opts.initialBackoffMs;
    const delay = this.#backoff;
    this.#backoff = Math.min(this.#backoff * 2, this.#opts.maxBackoffMs);
    this.#log.warn("tunnel down; restarting", { reason, delayMs: delay });
    this.#set({ status: "error", url: null, error: reason });
    this.#restartTimer = setTimeout(() => {
      this.#restartTimer = null;
      this.#spawn();
    }, delay);
  }
}

async function readLines(
  stream: ReadableStream<Uint8Array>,
  onLine: (line: string) => void,
): Promise<void> {
  const decoder = new TextDecoder();
  let buffer = "";
  try {
    for await (const chunk of stream) {
      buffer += decoder.decode(chunk, { stream: true });
      let nl = buffer.indexOf("\n");
      while (nl >= 0) {
        onLine(buffer.slice(0, nl));
        buffer = buffer.slice(nl + 1);
        nl = buffer.indexOf("\n");
      }
      // Bound memory if the child never prints a newline.
      if (buffer.length > MAX_LINE) buffer = buffer.slice(-MAX_LINE);
    }
  } catch {
    // stream closed with the process
  }
  if (buffer) onLine(buffer);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
