import { encodeMessage, type WrapperMessage } from "@repo/protocol";
import type { SharedSession } from "../sessions/session-source";
import { parseUpstreamFrame } from "./frames";

export interface SessionProxyOptions {
  session: SharedSession;
  onOpen(): void;
  onFrame(frame: WrapperMessage): void;
  /** Fired once when the upstream is gone for any reason other than `close()`. */
  onClose(reason: "failed" | "closed"): void;
  connectTimeoutMs: number;
  /** Input from one device that the host has not drained yet. */
  maxBufferedBytes: number;
}

/**
 * One loopback WebSocket to a session host (`apps/cli/server/local.ts`),
 * opened per attached device channel. Each connection is its own participant
 * on the host, so per-device `resize` works without the gateway tracking
 * sizes.
 */
export class SessionProxy {
  readonly #ws: WebSocket;
  readonly #opts: SessionProxyOptions;
  #open = false;
  #done = false;
  readonly #timer: ReturnType<typeof setTimeout>;

  constructor(opts: SessionProxyOptions) {
    this.#opts = opts;
    const query = opts.session.localToken
      ? `?token=${encodeURIComponent(opts.session.localToken)}`
      : "";
    this.#ws = new WebSocket(`ws://127.0.0.1:${opts.session.port}${query}`);
    this.#ws.binaryType = "arraybuffer";
    this.#timer = setTimeout(() => {
      if (!this.#open) this.#finish("failed");
    }, opts.connectTimeoutMs);
    this.#ws.addEventListener("open", () => {
      if (this.#done) return;
      clearTimeout(this.#timer);
      this.#open = true;
      opts.onOpen();
    });
    this.#ws.addEventListener("message", (event) => {
      if (this.#done) return;
      const frame = parseUpstreamFrame(event.data as string | ArrayBuffer);
      if (frame) opts.onFrame(frame);
    });
    this.#ws.addEventListener("close", () => this.#finish(this.#open ? "closed" : "failed"));
    this.#ws.addEventListener("error", () => this.#finish(this.#open ? "closed" : "failed"));
  }

  /** False when the frame could not be queued; the caller closes the device channel. */
  send(frame: WrapperMessage): boolean {
    if (!this.#open || this.#done) return false;
    if (this.#ws.bufferedAmount > this.#opts.maxBufferedBytes) return false;
    this.#ws.send(encodeMessage(frame));
    return true;
  }

  close(): void {
    if (this.#done) return;
    this.#done = true;
    clearTimeout(this.#timer);
    try {
      this.#ws.close(1000);
    } catch {
      // already closed
    }
  }

  #finish(reason: "failed" | "closed"): void {
    if (this.#done) return;
    this.#done = true;
    clearTimeout(this.#timer);
    try {
      this.#ws.close();
    } catch {
      // already closed
    }
    this.#opts.onClose(reason);
  }
}
