import type { ServerWebSocket } from "bun";
import {
  GATEWAY_CLOSE_CODES,
  classifyDeviceMessage,
  type AuthMessage,
  type DeviceControlMessage,
  type GatewayAccess,
  type GatewayControlMessage,
  type GatewayErrorCode,
  type GatewayRole,
  type GatewaySession,
  type PairMessage,
  type WrapperMessage,
} from "@repo/protocol";
import { ChannelProtocolError, SecureChannel } from "../channel/framing";
import { respondToHandshake } from "../channel/handshake";
import type { KeyPair } from "../crypto/primitives";
import type { SharedSession } from "../sessions/session-source";
import { errorMessage, type GatewayLogger } from "../util/runtime";
import { encodeFrameForDevice } from "./frames";
import { SessionProxy } from "./session-proxy";

export interface ChannelLimits {
  handshakeTimeoutMs: number;
  openingTimeoutMs: number;
  /** Bytes queued towards a device before the channel is closed as too slow. */
  maxBufferedBytes: number;
  upstreamConnectTimeoutMs: number;
  maxUpstreamBufferedBytes: number;
}

export type OpeningResult =
  | { ok: true; deviceId: string; role: GatewayRole; reply: GatewayControlMessage }
  | { ok: false; code: GatewayErrorCode; message: string; closeCode: number };

/** What a channel needs from the gateway. Keeps this file free of global state. */
export interface ChannelHost {
  readonly limits: ChannelLimits;
  readonly log: GatewayLogger;
  readonly staticKeyPair: KeyPair;
  pair(msg: PairMessage): OpeningResult;
  auth(msg: AuthMessage): OpeningResult;
  listSessions(role: GatewayRole): GatewaySession[];
  findSession(id: string): SharedSession | null;
  accessFor(role: GatewayRole, session: SharedSession): GatewayAccess;
  /** The channel finished opening (no longer counts as pending). */
  channelOpened(channel: DeviceChannel): void;
  channelClosed(channel: DeviceChannel, wasPending: boolean): void;
}

export interface ChannelSocketData {
  channel?: DeviceChannel;
}

type State = "handshake" | "opening" | "ready" | "attached" | "closed";

const CLOSE_REASONS: Record<number, string> = {
  1001: "gateway shutting down",
  4001: "session ended",
  4002: "protocol error",
  4003: "unauthorized",
  4008: "timed out or rate limited",
  4011: "session unshared",
  4012: "device revoked",
};

/**
 * One `/v1/channel` WebSocket. Everything a device sends is untrusted input,
 * including traffic that arrives from 127.0.0.1 through the tunnel; nothing
 * here looks at the remote address.
 */
export class DeviceChannel {
  #state: State = "handshake";
  #secure: SecureChannel | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #deviceId: string | null = null;
  #role: GatewayRole | null = null;
  #watching = false;
  #sessionUsed = false;
  #session: { id: string; access: GatewayAccess; proxy: SessionProxy } | null = null;

  constructor(
    private readonly ws: ServerWebSocket<ChannelSocketData>,
    private readonly host: ChannelHost,
  ) {
    this.#timer = setTimeout(
      () => this.close(GATEWAY_CLOSE_CODES.protocolError),
      host.limits.handshakeTimeoutMs,
    );
  }

  get deviceId(): string | null {
    return this.#deviceId;
  }

  get role(): GatewayRole | null {
    return this.#role;
  }

  get authenticated(): boolean {
    return this.#state === "ready" || this.#state === "attached";
  }

  get isPending(): boolean {
    return this.#state === "handshake" || this.#state === "opening";
  }

  get watching(): boolean {
    return this.#watching && this.#state === "ready";
  }

  get attachedSessionId(): string | null {
    return this.#session?.id ?? null;
  }

  handleWire(data: string | Uint8Array): void {
    if (this.#state === "closed") return;
    try {
      if (this.#state === "handshake") {
        this.#handshake(data);
        return;
      }
      const logical = this.#secure!.receive(data);
      if (logical) this.#handleLogical(logical);
    } catch (err) {
      if (err instanceof ChannelProtocolError) {
        this.host.log.debug("channel protocol error", { reason: err.message });
        this.close(GATEWAY_CLOSE_CODES.protocolError);
        return;
      }
      this.host.log.error("channel handler failed", { error: errorMessage(err) });
      this.close(GATEWAY_CLOSE_CODES.protocolError);
    }
  }

  #handshake(data: string | Uint8Array): void {
    const { message2, transport } = respondToHandshake(this.host.staticKeyPair, data);
    this.#secure = new SecureChannel(transport, (fragment) => this.#sendFragment(fragment));
    this.ws.sendBinary(message2);
    this.#state = "opening";
    this.#clearTimer();
    this.#timer = setTimeout(
      () => this.close(GATEWAY_CLOSE_CODES.timeout),
      this.host.limits.openingTimeoutMs,
    );
  }

  #handleLogical(bytes: Uint8Array): void {
    const result = classifyDeviceMessage(bytes);
    switch (result.kind) {
      case "protocol-error":
        throw new ChannelProtocolError(result.reason);
      case "invalid-control":
        this.#reject("bad_request", "Malformed or unexpected control message.", result.id);
        return;
      case "invalid-session":
        return;
      case "session":
        this.#handleFrame(result.frame);
        return;
      case "control":
        this.#handleControl(result.message);
    }
  }

  /** `bad_request` closes during opening (4.1) and keeps the channel otherwise. */
  #reject(code: GatewayErrorCode, message: string, id?: number): void {
    this.send({ t: "error", ...(id !== undefined ? { id } : {}), code, message });
    if (this.#state === "opening") this.close(GATEWAY_CLOSE_CODES.unauthorized);
  }

  #handleControl(msg: DeviceControlMessage): void {
    if (msg.t === "ping") {
      this.send({ t: "pong", ...(msg.id !== undefined ? { id: msg.id } : {}) });
      return;
    }
    if (msg.t === "pong") return;

    if (this.#state === "opening") {
      if (msg.t !== "pair" && msg.t !== "auth") {
        this.#reject("bad_request", "Expected pair or auth.", msg.id);
        return;
      }
      const result = msg.t === "pair" ? this.host.pair(msg) : this.host.auth(msg);
      if (!result.ok) {
        this.send({
          t: "error",
          ...(msg.id !== undefined ? { id: msg.id } : {}),
          code: result.code,
          message: result.message,
        });
        this.close(result.closeCode);
        return;
      }
      this.#clearTimer();
      this.#deviceId = result.deviceId;
      this.#role = result.role;
      this.#state = "ready";
      this.host.channelOpened(this);
      this.send({ ...result.reply, ...(msg.id !== undefined ? { id: msg.id } : {}) });
      return;
    }

    if (this.#state === "attached") {
      this.#reject("bad_request", "This channel carries a session.", msg.id);
      return;
    }

    switch (msg.t) {
      case "sessions.list":
        this.#sendSessions(msg.id);
        return;
      case "sessions.watch":
        this.#watching = true;
        this.#sendSessions(msg.id);
        return;
      case "sessions.unwatch":
        this.#watching = false;
        return;
      case "session.open":
        this.#openSession(msg.sessionId, msg.id);
        return;
      default:
        this.#reject("bad_request", "Already authenticated.", msg.id);
    }
  }

  #sendSessions(id?: number): void {
    this.send({
      t: "sessions",
      ...(id !== undefined ? { id } : {}),
      sessions: this.host.listSessions(this.#role!),
    });
  }

  /** Push the current list to a watching channel. */
  pushSessions(): void {
    if (this.watching) this.#sendSessions();
  }

  pushAddresses(addresses: string[]): void {
    if (this.authenticated) this.send({ t: "addresses", addresses });
  }

  #openSession(sessionId: string, id?: number): void {
    if (this.#sessionUsed) {
      this.#reject("bad_request", "A channel carries at most one session.", id);
      return;
    }
    const session = this.host.findSession(sessionId);
    if (!session) {
      this.#reject("not_found", "Session is not shared.", id);
      return;
    }
    this.#sessionUsed = true;
    this.#watching = false;
    const role = this.#role!;
    const access = this.host.accessFor(role, session);
    const proxy = new SessionProxy({
      session,
      connectTimeoutMs: this.host.limits.upstreamConnectTimeoutMs,
      maxBufferedBytes: this.host.limits.maxUpstreamBufferedBytes,
      onOpen: () => {
        if (this.#state !== "ready" || this.#session?.proxy !== proxy) return;
        this.#state = "attached";
        this.send({
          t: "session.ready",
          ...(id !== undefined ? { id } : {}),
          sessionId,
          access: this.#session.access,
        });
        this.#sendCaps();
      },
      onFrame: (frame) => this.#forwardToDevice(frame),
      onClose: (reason) => {
        if (this.#session?.proxy !== proxy) return;
        if (reason === "failed" && this.#state === "ready") {
          // The host is unreachable: report it like any other missing session.
          this.#session = null;
          this.#sessionUsed = false;
          this.send({
            t: "error",
            ...(id !== undefined ? { id } : {}),
            code: "not_found",
            message: "Session is not reachable.",
          });
          return;
        }
        this.close(GATEWAY_CLOSE_CODES.sessionEnded);
      },
    });
    this.#session = { id: sessionId, access, proxy };
  }

  #sendCaps(): void {
    const s = this.#session;
    if (!s) return;
    this.sendFrame({
      type: "viewer.caps",
      sessionId: s.id,
      peerId: this.#deviceId!,
      canInput: s.access === "rw",
      isOwner: this.#role === "owner",
    });
  }

  /** Re-evaluate access after the host toggled guest typing (section 5). */
  updateSession(session: SharedSession): void {
    const s = this.#session;
    if (!s || s.id !== session.id) return;
    const access = this.host.accessFor(this.#role!, session);
    if (access === s.access) return;
    s.access = access;
    if (this.#state === "attached") this.#sendCaps();
  }

  #forwardToDevice(frame: WrapperMessage): void {
    if (this.#state !== "attached") return;
    switch (frame.type) {
      case "session.opened":
      case "output":
      case "error":
      case "session.closed":
        this.sendFrame(frame);
        return;
      default:
        return;
    }
  }

  #handleFrame(frame: WrapperMessage): void {
    const s = this.#session;
    if (this.#state !== "attached" || !s) return;
    let forward: WrapperMessage;
    switch (frame.type) {
      case "input":
        if (s.access !== "rw") return;
        forward = { type: "input", sessionId: frame.sessionId, data: frame.data };
        break;
      case "resize":
        forward = { type: "resize", sessionId: frame.sessionId, size: frame.size };
        break;
      case "detach":
        forward = { type: "detach", sessionId: frame.sessionId };
        break;
      default:
        return;
    }
    // `from` is never forwarded: the host must not trust a device-chosen identity.
    if (!s.proxy.send(forward)) this.close(GATEWAY_CLOSE_CODES.timeout);
  }

  send(message: GatewayControlMessage): void {
    if (this.#state === "closed" || !this.#secure) return;
    this.#guardSend(() => this.#secure!.sendJson(message));
  }

  sendFrame(frame: WrapperMessage): void {
    if (this.#state === "closed" || !this.#secure) return;
    for (const bytes of encodeFrameForDevice(frame)) {
      // A previous chunk may have closed the channel (slow consumer).
      if ((this.#state as State) === "closed") return;
      this.#guardSend(() => this.#secure!.sendBytes(bytes));
    }
  }

  /** A send can fail midway when the channel closes under it (slow consumer); that is not an error. */
  #guardSend(fn: () => void): void {
    try {
      fn();
    } catch (err) {
      if (this.#state === "closed") return;
      this.host.log.error("send failed", { error: errorMessage(err) });
      this.close(GATEWAY_CLOSE_CODES.protocolError);
    }
  }

  /**
   * A fragment that cannot be queued would desynchronise the Noise nonces,
   * and an unbounded queue would let a slow device grow gateway memory; both
   * close the channel (4008). The device reconnects and gets a fresh replay.
   */
  #sendFragment(fragment: Uint8Array): void {
    if (this.#state === "closed") return;
    const status = this.ws.sendBinary(fragment);
    if (status === 0 || this.ws.getBufferedAmount() > this.host.limits.maxBufferedBytes) {
      this.host.log.warn("device too slow; closing channel");
      this.close(GATEWAY_CLOSE_CODES.timeout);
    }
  }

  close(code: number): void {
    if (this.#state === "closed") return;
    this.#cleanup();
    try {
      this.ws.close(code, CLOSE_REASONS[code] ?? "");
    } catch {
      // socket already gone
    }
  }

  /** The socket closed underneath us. */
  socketClosed(): void {
    if (this.#state !== "closed") this.#cleanup();
  }

  #cleanup(): void {
    const wasPending = this.isPending;
    this.#state = "closed";
    this.#clearTimer();
    this.#session?.proxy.close();
    this.#session = null;
    this.#secure?.destroy();
    this.host.channelClosed(this, wasPending);
  }

  #clearTimer(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
  }
}
