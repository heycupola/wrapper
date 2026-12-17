import type { Server } from "bun";
import {
  AUTH_MAX_FAILURES_PER_MINUTE,
  GATEWAY_CHANNEL_PATH,
  GATEWAY_CLOSE_CODES,
  GATEWAY_HANDSHAKE_TIMEOUT_MS,
  GATEWAY_HEALTH_PATH,
  GATEWAY_MAX_ADDRESSES,
  GATEWAY_MAX_FRAGMENT_WIRE_BYTES,
  GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  GATEWAY_MAX_PENDING_CHANNELS,
  GATEWAY_OPENING_TIMEOUT_MS,
  GATEWAY_PROTOCOL_VERSION,
  GATEWAY_SERVICE_NAME,
  encodePairingUri,
  formatPairingCode,
  type AuthMessage,
  type GatewayAccess,
  type GatewayInfo,
  type GatewayRole,
  type GatewaySession,
  type PairMessage,
} from "@repo/protocol";
import { constantTimeEqual } from "../crypto/primitives";
import { AddressMonitor, collectAddresses, type InterfaceMap } from "../net/addresses";
import { PairingManager, type PairingStatus } from "../pairing/pairing-manager";
import { SlidingWindowLimiter } from "../pairing/rate-limit";
import {
  sessionTitle,
  type SessionChange,
  type SessionSource,
  type SharedSession,
} from "../sessions/session-source";
import { DeviceStore, hashDeviceToken, type DeviceSummary } from "../store/devices";
import { loadOrCreateIdentity, type GatewayIdentity } from "../store/identity";
import { ensureSecureDir } from "../store/secure-files";
import type { TunnelProvider, TunnelState } from "../tunnel/tunnel";
import {
  errorMessage,
  silentLogger,
  systemClock,
  type Clock,
  type GatewayLogger,
} from "../util/runtime";
import {
  DeviceChannel,
  type ChannelHost,
  type ChannelLimits,
  type ChannelSocketData,
  type OpeningResult,
} from "./device-channel";

export interface GatewayLimits extends ChannelLimits {
  maxPendingChannels: number;
  /** All WebSockets at once, authenticated or not. */
  maxChannels: number;
  authMaxFailuresPerMinute: number;
  pairingTtlMs: number;
  pairingMaxWrongCodes: number;
  pairingMaxAttemptsPerMinute: number;
  /** Bun WebSocket idle timeout (seconds); Bun pings idle sockets and drops dead ones. */
  socketIdleTimeoutSec: number;
}

export const DEFAULT_GATEWAY_LIMITS: GatewayLimits = {
  handshakeTimeoutMs: GATEWAY_HANDSHAKE_TIMEOUT_MS,
  openingTimeoutMs: GATEWAY_OPENING_TIMEOUT_MS,
  maxBufferedBytes: 4 * 1024 * 1024,
  upstreamConnectTimeoutMs: 5000,
  maxUpstreamBufferedBytes: 1024 * 1024,
  maxPendingChannels: GATEWAY_MAX_PENDING_CHANNELS,
  maxChannels: 256,
  authMaxFailuresPerMinute: AUTH_MAX_FAILURES_PER_MINUTE,
  pairingTtlMs: 5 * 60_000,
  pairingMaxWrongCodes: 5,
  pairingMaxAttemptsPerMinute: 10,
  socketIdleTimeoutSec: 60,
};

export interface GatewayOptions {
  /** `<config>/gateway`: identity.json and devices.json live here (0700). */
  dataDir: string;
  /** Public port; 0 picks a free one. */
  port: number;
  /** Default `0.0.0.0` (section 2). */
  bind?: string;
  /** Display name for pairing and `gateway.name`. */
  name: string;
  /** Wrapper version reported in `gateway.version`. */
  version: string;
  sessions: SessionSource;
  /** `gateway.hosts` from config.json. */
  hosts?: string[];
  /**
   * Builds the tunnel provider when remote access is turned on. Must not
   * download anything; return null when no verified cloudflared exists so
   * the CLI can ask for consent first.
   */
  tunnelFactory?: () => Promise<TunnelProvider | null>;
  tunnelEnabled?: boolean;
  logger?: GatewayLogger;
  clock?: Clock;
  limits?: Partial<GatewayLimits>;
  addressPollMs?: number;
  /** Tests: fake network interfaces. */
  interfaces?: () => InterfaceMap;
}

export interface PairingTicket {
  windowId: string;
  role: GatewayRole;
  /** 8 characters; show `formattedCode` to humans. */
  code: string;
  formattedCode: string;
  uri: string;
  expiresAt: string;
  addresses: string[];
}

export interface ConnectedDeviceSummary extends DeviceSummary {
  /** Open authenticated channels. */
  channels: number;
}

export interface GatewayStatus {
  pid: number;
  version: string;
  gatewayId: string;
  name: string;
  publicKey: string;
  port: number;
  bind: string;
  startedAt: string;
  addresses: string[];
  tunnel: TunnelState & { enabled: boolean };
  pairing: { open: boolean; role?: GatewayRole; expiresAt?: string };
  devices: ConnectedDeviceSummary[];
  sessions: Array<{
    id: string;
    title: string;
    cwd: string;
    createdAt: string;
    guestInput: boolean;
    channels: number;
  }>;
}

export type TunnelToggleResult =
  | { ok: true; tunnel: TunnelState }
  | { ok: false; error: "unavailable" | "not_configured" };

export class GatewayError extends Error {
  override name = "GatewayError";
  constructor(
    readonly code: "no_addresses" | "not_found" | "invalid",
    message: string,
  ) {
    super(message);
  }
}

/**
 * The gateway process core: public listener, channel bookkeeping, and the
 * operations the control API exposes. Start with `startGateway`.
 */
export class Gateway {
  readonly identity: GatewayIdentity;
  readonly devices: DeviceStore;
  readonly pairing: PairingManager;
  readonly #opts: GatewayOptions;
  readonly #limits: GatewayLimits;
  readonly #log: GatewayLogger;
  readonly #clock: Clock;
  readonly #authFailures: SlidingWindowLimiter;
  readonly #channels = new Set<DeviceChannel>();
  #pending = 0;
  /** Token hashes of devices revoked during this run, so they get `revoked` instead of `unknown_device`. */
  readonly #revoked = new Map<string, string>();
  #server: Server<ChannelSocketData> | null = null;
  #addresses: AddressMonitor | null = null;
  #tunnel: TunnelProvider | null = null;
  #tunnelEnabled = false;
  #tunnelUnsub: (() => void) | null = null;
  #sessionsUnsub: (() => void) | null = null;
  readonly #startedAt: number;
  readonly #activityListeners = new Set<() => void>();
  readonly #channelHost: ChannelHost;
  #stopped = false;

  private constructor(opts: GatewayOptions) {
    this.#opts = opts;
    this.#limits = { ...DEFAULT_GATEWAY_LIMITS, ...opts.limits };
    this.#log = opts.logger ?? silentLogger;
    this.#clock = opts.clock ?? systemClock;
    this.#startedAt = this.#clock.now();
    ensureSecureDir(opts.dataDir);
    this.identity = loadOrCreateIdentity(opts.dataDir, { name: opts.name, clock: this.#clock });
    this.devices = new DeviceStore(opts.dataDir, { clock: this.#clock, logger: this.#log });
    this.pairing = new PairingManager({
      clock: this.#clock,
      ttlMs: this.#limits.pairingTtlMs,
      maxWrongCodes: this.#limits.pairingMaxWrongCodes,
      maxAttemptsPerMinute: this.#limits.pairingMaxAttemptsPerMinute,
    });
    this.#authFailures = new SlidingWindowLimiter(
      this.#limits.authMaxFailuresPerMinute,
      60_000,
      this.#clock,
    );
    this.pairing.onChange(() => this.#emitActivity());
    this.#channelHost = this.#buildChannelHost();
  }

  static async start(opts: GatewayOptions): Promise<Gateway> {
    const gateway = new Gateway(opts);
    gateway.#listen();
    gateway.#sessionsUnsub = opts.sessions.subscribe((changes) =>
      gateway.#onSessionChanges(changes),
    );
    gateway.#addresses = new AddressMonitor(
      () => gateway.#computeAddresses(),
      opts.addressPollMs ?? 5000,
    );
    gateway.#addresses.onChange((addresses) => {
      for (const c of gateway.#channels) c.pushAddresses(addresses);
    });
    if (opts.tunnelEnabled) {
      const result = await gateway.setTunnelEnabled(true);
      if (!result.ok)
        gateway.#log.warn("tunnel requested but unavailable", { error: result.error });
    }
    gateway.#log.info("gateway listening", { port: gateway.port });
    return gateway;
  }

  get port(): number {
    return this.#server?.port ?? 0;
  }

  get gatewayInfo(): GatewayInfo {
    return {
      id: this.identity.gatewayId,
      name: this.identity.name,
      version: this.#opts.version,
      protocol: GATEWAY_PROTOCOL_VERSION,
    };
  }

  addresses(): string[] {
    return this.#addresses?.addresses ?? this.#computeAddresses();
  }

  #computeAddresses(): string[] {
    return collectAddresses({
      port: this.port,
      hosts: this.#opts.hosts,
      tunnelUrl: this.#tunnel?.state().url ?? null,
      bind: this.#opts.bind,
      interfaces: this.#opts.interfaces?.(),
    }).slice(0, GATEWAY_MAX_ADDRESSES);
  }

  #listen(): void {
    const limits = this.#limits;
    this.#server = Bun.serve<ChannelSocketData>({
      port: this.#opts.port,
      hostname: this.#opts.bind ?? "0.0.0.0",
      // Nothing on the public port takes a body.
      maxRequestBodySize: 1024,
      fetch: (req, server) => {
        const url = new URL(req.url);
        if (req.method === "GET" && url.pathname === GATEWAY_HEALTH_PATH) {
          return Response.json({ ok: true, service: GATEWAY_SERVICE_NAME });
        }
        if (req.method === "GET" && url.pathname === GATEWAY_CHANNEL_PATH) {
          if (this.#stopped) return new Response("Shutting down", { status: 503 });
          if (
            this.#pending >= limits.maxPendingChannels ||
            this.#channels.size >= limits.maxChannels
          ) {
            return new Response("Busy", { status: 503 });
          }
          this.#pending += 1;
          if (server.upgrade(req, { data: {} })) return undefined;
          this.#pending -= 1;
          return new Response("Expected WebSocket upgrade", { status: 426 });
        }
        return new Response("Not found", { status: 404 });
      },
      websocket: {
        maxPayloadLength: GATEWAY_MAX_FRAGMENT_WIRE_BYTES,
        idleTimeout: limits.socketIdleTimeoutSec,
        sendPings: true,
        perMessageDeflate: false,
        // Above our own limit so Bun never silently drops a fragment; we close first.
        backpressureLimit: limits.maxBufferedBytes * 2,
        closeOnBackpressureLimit: false,
        open: (ws) => {
          const channel = new DeviceChannel(ws, this.#channelHost);
          ws.data.channel = channel;
          this.#channels.add(channel);
        },
        message: (ws, message) => {
          ws.data.channel?.handleWire(
            typeof message === "string" ? message : new Uint8Array(message),
          );
        },
        close: (ws) => {
          ws.data.channel?.socketClosed();
        },
      },
    });
  }

  #buildChannelHost(): ChannelHost {
    return {
      limits: this.#limits,
      log: this.#log,
      staticKeyPair: this.identity.keyPair,
      pair: (msg) => this.#pair(msg),
      auth: (msg) => this.#auth(msg),
      listSessions: (role) => this.#sessionsFor(role),
      findSession: (id) => this.#opts.sessions.list().find((s) => s.id === id) ?? null,
      accessFor: (role, session) => accessFor(role, session),
      channelOpened: () => {
        this.#pending -= 1;
        this.#emitActivity();
      },
      channelClosed: (channel, wasPending) => {
        if (wasPending) this.#pending -= 1;
        if (this.#channels.delete(channel)) this.#emitActivity();
      },
    };
  }

  #pair(msg: PairMessage): OpeningResult {
    const attempt = this.pairing.attempt(msg.code);
    if (!attempt.ok) {
      const rateLimited = attempt.error === "rate_limited";
      this.#log.info("pairing attempt rejected", { reason: attempt.error });
      return {
        ok: false,
        code: attempt.error,
        message: rateLimited
          ? "Too many attempts."
          : attempt.error === "expired_code"
            ? "Pairing window closed."
            : "Pairing code is wrong or already used.",
        closeCode: rateLimited ? GATEWAY_CLOSE_CODES.timeout : GATEWAY_CLOSE_CODES.unauthorized,
      };
    }
    let created: ReturnType<DeviceStore["create"]>;
    try {
      created = this.devices.create({
        name: msg.device.name,
        platform: msg.device.platform,
        role: attempt.role,
      });
    } catch (err) {
      this.pairing.abort(attempt.windowId);
      this.#log.warn("could not store paired device", { error: errorMessage(err) });
      return {
        ok: false,
        code: "bad_request",
        message: "Could not pair this device.",
        closeCode: GATEWAY_CLOSE_CODES.unauthorized,
      };
    }
    this.pairing.complete(attempt.windowId, created.device.id);
    this.#log.info("device paired", {
      deviceId: created.device.id,
      role: attempt.role,
      platform: msg.device.platform,
    });
    return {
      ok: true,
      deviceId: created.device.id,
      role: attempt.role,
      reply: {
        t: "paired",
        deviceId: created.device.id,
        token: created.token,
        role: attempt.role,
        gateway: this.gatewayInfo,
        addresses: this.addresses(),
      },
    };
  }

  /**
   * Section 7 auth. After 10 failures in a minute further failures get
   * `rate_limited` (close 4008), but a valid credential is still accepted:
   * tokens carry 256 bits so the limit adds no brute-force protection, and
   * refusing valid devices would let anyone who knows the tunnel URL lock
   * out the owner.
   */
  #auth(msg: AuthMessage): OpeningResult {
    const limited = this.#authFailures.isLimited();
    const device = this.devices.verify(msg.deviceId, msg.token);
    if (device) {
      this.devices.touch(device.id);
      this.#log.info("device authenticated", { deviceId: device.id });
      return {
        ok: true,
        deviceId: device.id,
        role: device.role,
        reply: {
          t: "ready",
          role: device.role,
          gateway: this.gatewayInfo,
          addresses: this.addresses(),
        },
      };
    }
    this.#authFailures.record();
    if (limited) {
      return {
        ok: false,
        code: "rate_limited",
        message: "Too many attempts.",
        closeCode: GATEWAY_CLOSE_CODES.timeout,
      };
    }
    const revokedHash = this.#revoked.get(msg.deviceId);
    const enc = new TextEncoder();
    const revoked =
      revokedHash !== undefined &&
      constantTimeEqual(enc.encode(hashDeviceToken(msg.token)), enc.encode(revokedHash));
    this.#log.info("auth rejected", { revoked });
    return revoked
      ? {
          ok: false,
          code: "revoked",
          message: "This device was removed.",
          closeCode: GATEWAY_CLOSE_CODES.unauthorized,
        }
      : {
          ok: false,
          code: "unknown_device",
          message: "Unknown device or wrong token.",
          closeCode: GATEWAY_CLOSE_CODES.unauthorized,
        };
  }

  #sessionsFor(role: GatewayRole): GatewaySession[] {
    const out: GatewaySession[] = [];
    let size = 64;
    for (const s of this.#opts.sessions.list()) {
      const entry: GatewaySession = {
        id: s.id,
        title: sessionTitle(s),
        shell: s.shell.slice(0, 1024),
        cwd: s.cwd.slice(0, 1024),
        createdAt: s.createdAt.slice(0, 64),
        access: accessFor(role, s),
      };
      size += JSON.stringify(entry).length * 3;
      // Keep the whole list inside one logical message even in absurd cases.
      if (size > GATEWAY_MAX_LOGICAL_MESSAGE_BYTES) break;
      out.push(entry);
    }
    return out;
  }

  #onSessionChanges(changes: SessionChange[]): void {
    for (const change of changes) {
      for (const channel of this.#channels) {
        if (change.type === "ended" && channel.attachedSessionId === change.sessionId) {
          channel.close(GATEWAY_CLOSE_CODES.sessionEnded);
        } else if (change.type === "unshared" && channel.attachedSessionId === change.sessionId) {
          channel.close(GATEWAY_CLOSE_CODES.sessionUnshared);
        } else if (change.type === "updated") {
          channel.updateSession(change.session);
        }
      }
    }
    for (const channel of this.#channels) channel.pushSessions();
    this.#emitActivity();
  }

  // ── operations for the control API ──────────────────────────────────────

  openPairing(role: GatewayRole = "owner"): PairingTicket {
    const addresses = this.addresses();
    if (addresses.length === 0) {
      throw new GatewayError(
        "no_addresses",
        "The gateway has no reachable address (no LAN, VPN, host, or tunnel).",
      );
    }
    const window = this.pairing.open(role);
    return {
      windowId: window.windowId,
      role,
      code: window.code,
      formattedCode: formatPairingCode(window.code),
      uri: encodePairingUri({
        publicKey: this.identity.publicKey,
        code: window.code,
        name: this.identity.name,
        addresses,
      }),
      expiresAt: new Date(window.expiresAt).toISOString(),
      addresses,
    };
  }

  pairingStatus(windowId: string): PairingStatus | null {
    return this.pairing.status(windowId);
  }

  waitForPairing(windowId: string, timeoutMs: number): Promise<PairingStatus | null> {
    return this.pairing.wait(windowId, timeoutMs);
  }

  cancelPairing(windowId: string): boolean {
    return this.pairing.cancel(windowId);
  }

  listDevices(): ConnectedDeviceSummary[] {
    const counts = new Map<string, number>();
    for (const c of this.#channels) {
      if (c.authenticated && c.deviceId) counts.set(c.deviceId, (counts.get(c.deviceId) ?? 0) + 1);
    }
    return this.devices.list().map((d) => ({ ...d, channels: counts.get(d.id) ?? 0 }));
  }

  /** Remove a device and close its live channels with 4012. */
  revokeDevice(id: string): boolean {
    const tokenHash = this.devices.revoke(id);
    if (tokenHash === null) return false;
    // Only the hash is kept, so a later attempt with that token can be told it was revoked.
    this.#revoked.set(id, tokenHash);
    for (const c of this.#channels) {
      if (c.deviceId === id) c.close(GATEWAY_CLOSE_CODES.deviceRevoked);
    }
    this.#log.info("device revoked", { deviceId: id });
    return true;
  }

  renameDevice(id: string, name: string): boolean {
    return this.devices.rename(id, name);
  }

  tunnelState(): TunnelState & { enabled: boolean } {
    const state = this.#tunnel?.state() ?? { status: "off" as const, url: null, error: null };
    return { ...state, enabled: this.#tunnelEnabled };
  }

  async setTunnelEnabled(enabled: boolean): Promise<TunnelToggleResult> {
    if (!enabled) {
      this.#tunnelEnabled = false;
      const tunnel = this.#tunnel;
      this.#tunnel = null;
      this.#tunnelUnsub?.();
      this.#tunnelUnsub = null;
      await tunnel?.stop();
      this.#addresses?.refresh();
      return { ok: true, tunnel: this.tunnelState() };
    }
    if (this.#tunnel) return { ok: true, tunnel: this.tunnelState() };
    if (!this.#opts.tunnelFactory) return { ok: false, error: "not_configured" };
    const tunnel = await this.#opts.tunnelFactory();
    if (!tunnel) return { ok: false, error: "unavailable" };
    if (this.#stopped) {
      await tunnel.stop();
      return { ok: false, error: "unavailable" };
    }
    this.#tunnel = tunnel;
    this.#tunnelEnabled = true;
    this.#tunnelUnsub = tunnel.onChange(() => this.#addresses?.refresh());
    tunnel.start(this.port);
    return { ok: true, tunnel: this.tunnelState() };
  }

  status(): GatewayStatus {
    const pairing = this.pairing.current();
    const sessionChannels = new Map<string, number>();
    for (const c of this.#channels) {
      const id = c.attachedSessionId;
      if (id) sessionChannels.set(id, (sessionChannels.get(id) ?? 0) + 1);
    }
    return {
      pid: process.pid,
      version: this.#opts.version,
      gatewayId: this.identity.gatewayId,
      name: this.identity.name,
      publicKey: this.identity.publicKey,
      port: this.port,
      bind: this.#opts.bind ?? "0.0.0.0",
      startedAt: new Date(this.#startedAt).toISOString(),
      addresses: this.addresses(),
      tunnel: this.tunnelState(),
      pairing: pairing
        ? { open: true, role: pairing.role, expiresAt: new Date(pairing.expiresAt).toISOString() }
        : { open: false },
      devices: this.listDevices().filter((d) => d.channels > 0),
      sessions: this.#opts.sessions.list().map((s) => ({
        id: s.id,
        title: sessionTitle(s),
        cwd: s.cwd,
        createdAt: s.createdAt,
        guestInput: s.guestInput,
        channels: sessionChannels.get(s.id) ?? 0,
      })),
    };
  }

  /** Section 10: nothing shared, no pairing window, no authenticated device. */
  isIdle(): boolean {
    if (this.#opts.sessions.list().length > 0) return false;
    if (this.pairing.hasOpenWindow()) return false;
    for (const c of this.#channels) if (c.authenticated) return false;
    return true;
  }

  /** Fires when something that affects `isIdle` may have changed. */
  onActivity(listener: () => void): () => void {
    this.#activityListeners.add(listener);
    return () => this.#activityListeners.delete(listener);
  }

  #emitActivity(): void {
    for (const l of this.#activityListeners) l();
  }

  async stop(): Promise<void> {
    if (this.#stopped) return;
    this.#stopped = true;
    this.#sessionsUnsub?.();
    this.#addresses?.stop();
    for (const c of this.#channels) c.close(GATEWAY_CLOSE_CODES.shuttingDown);
    await this.setTunnelEnabled(false).catch(() => undefined);
    try {
      this.devices.flush();
    } catch (err) {
      this.#log.warn("could not flush devices", { error: errorMessage(err) });
    }
    // Bun can hang briefly on recently closed sockets; do not block shutdown on it.
    await Promise.race([this.#server?.stop(true), new Promise((r) => setTimeout(r, 500))]);
    this.#server = null;
    this.#log.info("gateway stopped");
  }
}

export function accessFor(
  role: GatewayRole,
  session: Pick<SharedSession, "guestInput">,
): GatewayAccess {
  return role === "owner" || session.guestInput ? "rw" : "view";
}

export function startGateway(opts: GatewayOptions): Promise<Gateway> {
  return Gateway.start(opts);
}

export { hashDeviceToken };
