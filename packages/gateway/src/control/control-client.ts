import type { GatewayRole } from "@repo/protocol";
import type { ConnectedDeviceSummary, GatewayStatus, PairingTicket } from "../server/gateway";
import type { TunnelState } from "../tunnel/tunnel";
import {
  CONTROL_API_PREFIX,
  CONTROL_MAX_WAIT_MS,
  ControlErrorBodySchema,
  type ControlErrorCode,
  type ControlPairingStatus,
} from "./control-api";

export class GatewayControlError extends Error {
  override name = "GatewayControlError";
  constructor(
    /** HTTP status, or 0 when the gateway could not be reached. */
    readonly status: number,
    readonly code: ControlErrorCode | "unreachable",
    message: string,
  ) {
    super(message);
  }
}

export interface GatewayControlClientOptions {
  /** `controlPort` from gateway.json. */
  port: number;
  /** `controlToken` from gateway.json. */
  token: string;
  /** Per-request timeout for everything except long polls. Default 5 s. */
  timeoutMs?: number;
  fetch?: typeof fetch;
}

export type TunnelInfo = TunnelState & { enabled: boolean };

/**
 * Typed client for the local control API (GATEWAY.md section 12). The CLI
 * builds one from `<state>/gateway.json`, usually via `isGatewayRunning` or
 * `ensureGatewayRunning`.
 */
export class GatewayControlClient {
  readonly #base: string;
  readonly #token: string;
  readonly #timeoutMs: number;
  readonly #fetch: typeof fetch;

  constructor(opts: GatewayControlClientOptions) {
    this.#base = `http://127.0.0.1:${opts.port}${CONTROL_API_PREFIX}`;
    this.#token = opts.token;
    this.#timeoutMs = opts.timeoutMs ?? 5000;
    this.#fetch = opts.fetch ?? fetch;
  }

  status(): Promise<GatewayStatus> {
    return this.#request("GET", "/status");
  }

  /** Open a pairing window (cancelling any open one) and get the URI and code to show. */
  openPairing(role: GatewayRole = "owner"): Promise<PairingTicket> {
    return this.#request("POST", "/pairing", { role });
  }

  /** Current state; with `waitMs`, holds until it leaves `open` or the wait (max 60 s) ends. */
  async pairingStatus(windowId: string, waitMs?: number): Promise<ControlPairingStatus> {
    const wait = waitMs === undefined ? "" : `?wait=${Math.max(0, Math.floor(waitMs))}`;
    const res = await this.#request<{ status: ControlPairingStatus }>(
      "GET",
      `/pairing/${encodeURIComponent(windowId)}${wait}`,
      undefined,
      waitMs === undefined ? undefined : Math.min(waitMs, CONTROL_MAX_WAIT_MS) + this.#timeoutMs,
    );
    return res.status;
  }

  /**
   * Long-poll until the window is paired, expires, is cancelled or is
   * invalidated, or `timeoutMs` passes (then the last `open` state is
   * returned). `signal` stops waiting early.
   */
  async waitForPairing(
    windowId: string,
    opts: { timeoutMs?: number; signal?: AbortSignal } = {},
  ): Promise<ControlPairingStatus> {
    const deadline = Date.now() + (opts.timeoutMs ?? Number.POSITIVE_INFINITY);
    for (;;) {
      const left = deadline - Date.now();
      const status = await this.pairingStatus(
        windowId,
        Math.max(0, Math.min(left, CONTROL_MAX_WAIT_MS)),
      );
      if (status.state !== "open" || left <= 0 || opts.signal?.aborted) return status;
    }
  }

  async cancelPairing(windowId: string): Promise<void> {
    await this.#request("DELETE", `/pairing/${encodeURIComponent(windowId)}`);
  }

  async listDevices(): Promise<ConnectedDeviceSummary[]> {
    return (await this.#request<{ devices: ConnectedDeviceSummary[] }>("GET", "/devices")).devices;
  }

  /** Removes the device and closes its channels with 4012. */
  async revokeDevice(deviceId: string): Promise<void> {
    await this.#request("DELETE", `/devices/${encodeURIComponent(deviceId)}`);
  }

  async renameDevice(deviceId: string, name: string): Promise<void> {
    await this.#request("PATCH", `/devices/${encodeURIComponent(deviceId)}`, { name });
  }

  async tunnel(): Promise<TunnelInfo> {
    return (await this.#request<{ tunnel: TunnelInfo }>("GET", "/tunnel")).tunnel;
  }

  /** Fails with `unavailable` when no verified cloudflared exists (download needs consent). */
  async setTunnelEnabled(enabled: boolean): Promise<TunnelInfo> {
    return (await this.#request<{ tunnel: TunnelInfo }>("PUT", "/tunnel", { enabled })).tunnel;
  }

  /** Asks the gateway to exit; it answers before shutting down. */
  async stop(): Promise<void> {
    await this.#request("POST", "/stop");
  }

  async #request<T>(
    method: string,
    path: string,
    body?: unknown,
    timeoutMs = this.#timeoutMs,
  ): Promise<T> {
    let res: Response;
    try {
      res = await this.#fetch(`${this.#base}${path}`, {
        method,
        headers: {
          authorization: `Bearer ${this.#token}`,
          ...(body === undefined ? {} : { "content-type": "application/json" }),
        },
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: AbortSignal.timeout(timeoutMs),
      });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      throw new GatewayControlError(0, "unreachable", `gateway unreachable: ${message}`);
    }
    let json: unknown;
    try {
      json = await res.json();
    } catch {
      throw new GatewayControlError(res.status, "internal", "gateway sent a non-JSON reply");
    }
    if (!res.ok) {
      const parsed = ControlErrorBodySchema.safeParse(json);
      if (parsed.success) {
        throw new GatewayControlError(
          res.status,
          parsed.data.error.code,
          parsed.data.error.message,
        );
      }
      throw new GatewayControlError(res.status, "internal", `gateway replied ${res.status}`);
    }
    return json as T;
  }
}
