import {
  GATEWAY_CLOSE_CODES,
  classifyGatewayAddress,
  classifyGatewayMessage,
  decodeBase64Url,
  gatewayChannelUrl,
  normalizeGatewayAddress,
  type DeviceInfo,
  type GatewayControlMessage,
  type GatewayErrorCode,
  type GatewayInfo,
  type GatewayRole,
  type GatewaySession,
  type GatewayAccess,
  type WrapperMessage,
  encodeMessage,
} from "@repo/protocol";
import { ChannelProtocolError, SecureChannel } from "../channel/framing";
import { initiateHandshake } from "../channel/handshake";

export interface DeviceCredentials {
  deviceId: string;
  token: string;
}

export interface GatewayClientOptions {
  /** Stored or scanned addresses, in preference order. */
  addresses: string[];
  /** Gateway static public key: base64url (pairing URI `k`) or 32 bytes. */
  publicKey: string | Uint8Array;
  /** Overall budget for connecting and opening. Default 15 s. */
  timeoutMs?: number;
  /** Delay before dialling public addresses (section 9). Default 400 ms. */
  publicDelayMs?: number;
  /** Override the WebSocket constructor (tests). */
  WebSocket?: typeof WebSocket;
}

export type ConnectOptions = GatewayClientOptions &
  (
    | { auth: DeviceCredentials; pair?: never }
    | { pair: { code: string; device: DeviceInfo }; auth?: never }
  );

/** A refusal from the gateway (`error` message) or a close code during opening. */
export class GatewayClientError extends Error {
  override name = "GatewayClientError";
  constructor(
    message: string,
    readonly code: GatewayErrorCode | "connect_failed" | "timeout" | "closed" | "protocol_error",
    readonly closeCode?: number,
  ) {
    super(message);
  }
}

export interface CloseInfo {
  code: number;
  reason: string;
}

type Inbound =
  | { kind: "control"; message: GatewayControlMessage }
  | { kind: "session"; frame: WrapperMessage };

/** One encrypted WebSocket channel after the handshake. */
class ClientChannel {
  readonly closed: Promise<CloseInfo>;
  #secure: SecureChannel | null = null;
  #onMessage: ((m: Inbound) => void) | null = null;
  #closedInfo: CloseInfo | null = null;
  #resolveClosed!: (info: CloseInfo) => void;

  private constructor(
    readonly address: string,
    private readonly ws: WebSocket,
  ) {
    this.closed = new Promise((resolve) => {
      this.#resolveClosed = resolve;
    });
  }

  static connect(
    address: string,
    publicKey: Uint8Array,
    WS: typeof WebSocket,
    signal: AbortSignal,
  ): Promise<ClientChannel> {
    return new Promise((resolve, reject) => {
      let ws: WebSocket;
      try {
        ws = new WS(gatewayChannelUrl(address));
      } catch (err) {
        reject(
          new GatewayClientError(
            `cannot dial ${address}: ${(err as Error).message}`,
            "connect_failed",
          ),
        );
        return;
      }
      ws.binaryType = "arraybuffer";
      const channel = new ClientChannel(address, ws);
      let handshake: ReturnType<typeof initiateHandshake>;
      try {
        handshake = initiateHandshake(publicKey);
      } catch {
        ws.close();
        reject(new GatewayClientError("invalid gateway public key", "protocol_error"));
        return;
      }
      let settled = false;
      const fail = (error: GatewayClientError) => {
        if (settled) return;
        settled = true;
        try {
          ws.close();
        } catch {
          // ignore
        }
        reject(error);
      };
      const onAbort = () => fail(new GatewayClientError("cancelled", "closed"));
      signal.addEventListener("abort", onAbort, { once: true });
      ws.addEventListener("open", () => ws.send(handshake.message1));
      ws.addEventListener("message", (event) => {
        const data =
          typeof event.data === "string" ? event.data : new Uint8Array(event.data as ArrayBuffer);
        if (!settled) {
          try {
            const transport = handshake.finish(data);
            channel.#secure = new SecureChannel(transport, (fragment) => ws.send(fragment));
            settled = true;
            signal.removeEventListener("abort", onAbort);
            resolve(channel);
          } catch {
            fail(
              new GatewayClientError(
                "handshake failed: wrong gateway key or corrupted reply",
                "protocol_error",
              ),
            );
          }
          return;
        }
        channel.#receive(data);
      });
      ws.addEventListener("close", (event) => {
        channel.#finish({ code: event.code, reason: event.reason });
        fail(
          new GatewayClientError(
            `connection to ${address} closed (${event.code})`,
            "connect_failed",
            event.code,
          ),
        );
      });
      ws.addEventListener("error", () =>
        fail(new GatewayClientError(`cannot reach ${address}`, "connect_failed")),
      );
    });
  }

  onMessage(handler: (m: Inbound) => void): void {
    this.#onMessage = handler;
  }

  #receive(data: string | Uint8Array): void {
    try {
      const logical = this.#secure!.receive(data);
      if (!logical) return;
      const result = classifyGatewayMessage(logical);
      if (result.kind === "protocol-error") throw new ChannelProtocolError(result.reason);
      if (result.kind === "control")
        this.#onMessage?.({ kind: "control", message: result.message });
      else if (result.kind === "session")
        this.#onMessage?.({ kind: "session", frame: result.frame });
    } catch (err) {
      if (err instanceof ChannelProtocolError) this.close(GATEWAY_CLOSE_CODES.protocolError);
      else throw err;
    }
  }

  send(value: unknown): void {
    if (this.#closedInfo || this.ws.readyState !== this.ws.OPEN) return;
    this.#secure!.sendJson(value);
  }

  sendRaw(json: string): void {
    if (this.#closedInfo || this.ws.readyState !== this.ws.OPEN) return;
    this.#secure!.sendBytes(new TextEncoder().encode(json));
  }

  get bufferedAmount(): number {
    return this.ws.bufferedAmount;
  }

  close(code = 1000): void {
    try {
      this.ws.close(code);
    } catch {
      // already closed
    }
  }

  #finish(info: CloseInfo): void {
    if (this.#closedInfo) return;
    this.#closedInfo = info;
    this.#secure?.destroy();
    this.#resolveClosed(info);
  }
}

/**
 * An opened (paired or authenticated) channel. Use one connection for the
 * session list and another per terminal: a channel carries at most one
 * session (section 4.3).
 */
export class GatewayConnection {
  readonly role: GatewayRole;
  readonly gateway: GatewayInfo;
  /** Present only right after pairing: store it, it is never sent again. */
  readonly credentials: DeviceCredentials | null;
  #addresses: string[];
  readonly #channel: ClientChannel;
  #nextId = 1;
  readonly #pending = new Map<
    number,
    { resolve: (m: GatewayControlMessage) => void; reject: (e: Error) => void }
  >();
  readonly #frameListeners = new Set<(frame: WrapperMessage) => void>();
  readonly #sessionsListeners = new Set<(sessions: GatewaySession[]) => void>();
  readonly #addressListeners = new Set<(addresses: string[]) => void>();
  #sessionId: string | null = null;

  /** @internal */
  constructor(
    channel: ClientChannel,
    opened: Extract<GatewayControlMessage, { t: "paired" | "ready" }>,
  ) {
    this.#channel = channel;
    this.role = opened.role;
    this.gateway = opened.gateway;
    this.#addresses = opened.addresses;
    this.credentials =
      opened.t === "paired" ? { deviceId: opened.deviceId, token: opened.token } : null;
    channel.onMessage((m) => this.#dispatch(m));
    void channel.closed.then((info) => {
      for (const p of this.#pending.values()) {
        p.reject(new GatewayClientError(`channel closed (${info.code})`, "closed", info.code));
      }
      this.#pending.clear();
    });
  }

  /** The address this connection won the race on. */
  get address(): string {
    return this.#channel.address;
  }

  /** Latest list from `paired`/`ready`/`addresses`; persist it. */
  get addresses(): string[] {
    return [...this.#addresses];
  }

  get closed(): Promise<CloseInfo> {
    return this.#channel.closed;
  }

  #dispatch(m: Inbound): void {
    if (m.kind === "session") {
      for (const l of this.#frameListeners) l(m.frame);
      return;
    }
    const msg = m.message;
    if (msg.t === "ping") {
      this.#channel.send({ t: "pong", ...(msg.id !== undefined ? { id: msg.id } : {}) });
      return;
    }
    if (msg.t === "addresses") {
      this.#addresses = msg.addresses;
      for (const l of this.#addressListeners) l(msg.addresses);
      return;
    }
    if (msg.t === "sessions" && msg.id === undefined) {
      for (const l of this.#sessionsListeners) l(msg.sessions);
      return;
    }
    const id = "id" in msg ? msg.id : undefined;
    if (id === undefined) return;
    const pending = this.#pending.get(id);
    if (!pending) return;
    this.#pending.delete(id);
    if (msg.t === "error") pending.reject(new GatewayClientError(msg.message, msg.code));
    else pending.resolve(msg);
  }

  #request<T extends GatewayControlMessage["t"]>(
    message: Record<string, unknown>,
    expect: T,
    timeoutMs = 10_000,
  ): Promise<Extract<GatewayControlMessage, { t: T }>> {
    const id = this.#nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.#pending.delete(id);
        reject(new GatewayClientError(`${String(message.t)} timed out`, "timeout"));
      }, timeoutMs);
      this.#pending.set(id, {
        resolve: (m) => {
          clearTimeout(timer);
          if (m.t === expect) resolve(m as Extract<GatewayControlMessage, { t: T }>);
          else reject(new GatewayClientError(`unexpected reply ${m.t}`, "protocol_error"));
        },
        reject: (e) => {
          clearTimeout(timer);
          reject(e);
        },
      });
      this.#channel.send({ ...message, id });
    });
  }

  async listSessions(): Promise<GatewaySession[]> {
    return (await this.#request({ t: "sessions.list" }, "sessions")).sessions;
  }

  /** Subscribe to the live list; the first call delivers the current list. */
  async watchSessions(listener: (sessions: GatewaySession[]) => void): Promise<() => void> {
    this.#sessionsListeners.add(listener);
    const first = await this.#request({ t: "sessions.watch" }, "sessions");
    listener(first.sessions);
    return () => {
      this.#sessionsListeners.delete(listener);
      if (this.#sessionsListeners.size === 0) this.#channel.send({ t: "sessions.unwatch" });
    };
  }

  /** Attach this channel to a session. Frames then arrive through `onFrame`. */
  async openSession(sessionId: string): Promise<{ access: GatewayAccess }> {
    const ready = await this.#request({ t: "session.open", sessionId }, "session.ready");
    this.#sessionId = sessionId;
    return { access: ready.access };
  }

  onFrame(listener: (frame: WrapperMessage) => void): () => void {
    this.#frameListeners.add(listener);
    return () => this.#frameListeners.delete(listener);
  }

  onAddresses(listener: (addresses: string[]) => void): () => void {
    this.#addressListeners.add(listener);
    return () => this.#addressListeners.delete(listener);
  }

  /** Send a session frame (`input`, `resize`, `detach`). */
  sendFrame(frame: WrapperMessage): void {
    this.#channel.sendRaw(encodeMessage(frame));
  }

  sendInput(data: string): void {
    if (!this.#sessionId) throw new Error("no session open");
    this.sendFrame({ type: "input", sessionId: this.#sessionId, data });
  }

  resize(cols: number, rows: number): void {
    if (!this.#sessionId) throw new Error("no session open");
    this.sendFrame({ type: "resize", sessionId: this.#sessionId, size: { cols, rows } });
  }

  async ping(): Promise<void> {
    await this.#request({ t: "ping" }, "pong");
  }

  close(code = 1000): void {
    this.#channel.close(code);
  }

  /** Bytes queued by the WebSocket; callers sending bulk input can pace on it. */
  get bufferedAmount(): number {
    return this.#channel.bufferedAmount;
  }
}

/**
 * Connect to a gateway: dial every address (private ones at once, public
 * ones after `publicDelayMs`), complete the Noise handshake, then `auth` or
 * `pair`. With `auth`, the first channel to reach `ready` wins; with `pair`
 * the race ends at the handshake and `pair` goes out on one channel only,
 * because a code is single use (section 9).
 */
export async function connectGateway(opts: ConnectOptions): Promise<GatewayConnection> {
  const publicKey =
    typeof opts.publicKey === "string" ? decodeBase64Url(opts.publicKey) : opts.publicKey;
  if (!publicKey || publicKey.length !== 32)
    throw new GatewayClientError("invalid gateway public key", "protocol_error");
  const addresses = [
    ...new Set(
      opts.addresses.map((a) => normalizeGatewayAddress(a)).filter((a): a is string => a !== null),
    ),
  ];
  if (addresses.length === 0) throw new GatewayClientError("no valid addresses", "connect_failed");
  const WS = opts.WebSocket ?? WebSocket;
  const timeoutMs = opts.timeoutMs ?? 15_000;
  const publicDelayMs = opts.publicDelayMs ?? 400;
  const abort = new AbortController();
  const channels: ClientChannel[] = [];
  const timers: ReturnType<typeof setTimeout>[] = [];

  return new Promise<GatewayConnection>((resolve, reject) => {
    let settled = false;
    let remaining = addresses.length;
    let lastError: GatewayClientError = new GatewayClientError(
      "could not reach the gateway",
      "connect_failed",
    );
    const overall = setTimeout(
      () => finish(new GatewayClientError("timed out connecting to the gateway", "timeout")),
      timeoutMs,
    );

    const finish = (result: GatewayConnection | GatewayClientError, winner?: ClientChannel) => {
      if (settled) return;
      settled = true;
      clearTimeout(overall);
      for (const t of timers) clearTimeout(t);
      abort.abort();
      for (const c of channels) if (c !== winner) c.close();
      if (result instanceof GatewayConnection) resolve(result);
      else reject(result);
    };
    const attemptFailed = (error: GatewayClientError) => {
      lastError = error;
      remaining -= 1;
      if (remaining === 0) finish(lastError);
    };

    const open = (channel: ClientChannel): Promise<GatewayConnection> =>
      new Promise((res, rej) => {
        channel.onMessage((m) => {
          if (m.kind !== "control") return;
          const msg = m.message;
          if (msg.t === "ready" || msg.t === "paired") res(new GatewayConnection(channel, msg));
          else if (msg.t === "error") rej(new GatewayClientError(msg.message, msg.code));
        });
        void channel.closed.then((info) =>
          rej(
            new GatewayClientError(
              `gateway closed the channel (${info.code})`,
              "closed",
              info.code,
            ),
          ),
        );
        if (opts.auth)
          channel.send({ t: "auth", deviceId: opts.auth.deviceId, token: opts.auth.token });
        else channel.send({ t: "pair", code: opts.pair!.code, device: opts.pair!.device });
      });

    let pairingStarted = false;
    const dial = (address: string) => {
      if (settled) return;
      ClientChannel.connect(address, publicKey, WS, abort.signal).then(
        (channel) => {
          if (settled) {
            channel.close();
            return;
          }
          channels.push(channel);
          if (opts.pair) {
            if (pairingStarted) {
              channel.close();
              return;
            }
            pairingStarted = true;
            // Stop the other dials: only this channel may carry the code.
            for (const c of channels) if (c !== channel) c.close();
            open(channel).then(
              (conn) => finish(conn, channel),
              (err: GatewayClientError) => finish(err),
            );
            return;
          }
          open(channel).then(
            (conn) => finish(conn, channel),
            (err: GatewayClientError) => {
              // A refusal is authoritative (same gateway on every path); a drop is not.
              if (err.code !== "closed") finish(err);
              else attemptFailed(err);
            },
          );
        },
        (err: GatewayClientError) => {
          if (!pairingStarted) attemptFailed(err);
        },
      );
    };

    for (const address of addresses) {
      if (classifyGatewayAddress(address) === "private") dial(address);
      else timers.push(setTimeout(() => dial(address), publicDelayMs));
    }
  });
}
