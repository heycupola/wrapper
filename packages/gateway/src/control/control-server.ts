import { DEVICE_ID_PATTERN, isValidDisplayName, DEVICE_NAME_MAX_LENGTH } from "@repo/protocol";
import type { Server } from "bun";
import type { z } from "zod";
import { constantTimeEqual } from "../crypto/primitives";
import type { PairingStatus } from "../pairing/pairing-manager";
import { GatewayError, type Gateway } from "../server/gateway";
import { errorMessage, silentLogger, type GatewayLogger } from "../util/runtime";
import {
  CONTROL_API_PREFIX,
  CONTROL_MAX_BODY_BYTES,
  CONTROL_MAX_WAITERS,
  CONTROL_MAX_WAIT_MS,
  OpenPairingBodySchema,
  RenameDeviceBodySchema,
  TunnelBodySchema,
  WINDOW_ID_PATTERN,
  type ControlErrorCode,
  type ControlPairingStatus,
} from "./control-api";

export interface ControlServerOptions {
  gateway: Gateway;
  /** Bearer token; 32 random bytes, base64url. */
  token: string;
  /** 0 picks a free port (the usual case: the port is published in gateway.json). */
  port?: number;
  /** Called after `POST /v1/stop` has been answered. */
  onStop: () => void;
  logger?: GatewayLogger;
}

const LOOPBACK_HOSTS = new Set(["127.0.0.1", "localhost"]);

class HttpError extends Error {
  constructor(
    readonly status: number,
    readonly code: ControlErrorCode,
    message: string,
  ) {
    super(message);
  }
}

export function toControlPairingStatus(status: PairingStatus): ControlPairingStatus {
  return status.state === "open"
    ? { state: "open", expiresAt: new Date(status.expiresAt).toISOString() }
    : status;
}

/**
 * The local control listener (GATEWAY.md section 12). It binds 127.0.0.1
 * only and requires the bearer token from `<state>/gateway.json`, which only
 * the owning user can read. Requests carrying an `Origin` header or a
 * non-loopback `Host` are refused, so a web page cannot reach it through
 * the browser even by DNS rebinding.
 */
export class ControlServer {
  readonly #opts: ControlServerOptions;
  readonly #log: GatewayLogger;
  readonly #token: Uint8Array;
  readonly #server: Server<undefined>;
  #waiters = 0;

  constructor(opts: ControlServerOptions) {
    this.#opts = opts;
    this.#log = opts.logger ?? silentLogger;
    this.#token = new TextEncoder().encode(opts.token);
    this.#server = Bun.serve({
      hostname: "127.0.0.1",
      port: opts.port ?? 0,
      maxRequestBodySize: CONTROL_MAX_BODY_BYTES,
      // Long polls hold a request for up to CONTROL_MAX_WAIT_MS.
      idleTimeout: Math.ceil(CONTROL_MAX_WAIT_MS / 1000) + 15,
      fetch: (req) => this.#handle(req),
      error: (err) => {
        this.#log.error("control request failed", { error: errorMessage(err) });
        return errorResponse(new HttpError(500, "internal", "internal error"));
      },
    });
  }

  get port(): number {
    return this.#server.port ?? 0;
  }

  async stop(): Promise<void> {
    await Promise.race([this.#server.stop(true), Bun.sleep(500)]);
  }

  async #handle(req: Request): Promise<Response> {
    try {
      this.#checkRequest(req);
      return Response.json(await this.#route(req));
    } catch (err) {
      if (err instanceof HttpError) return errorResponse(err);
      if (err instanceof GatewayError) {
        const status = err.code === "not_found" ? 404 : err.code === "invalid" ? 400 : 409;
        const code: ControlErrorCode =
          err.code === "invalid" ? "bad_request" : (err.code satisfies ControlErrorCode);
        return errorResponse(new HttpError(status, code, err.message));
      }
      this.#log.error("control request failed", { error: errorMessage(err) });
      return errorResponse(new HttpError(500, "internal", "internal error"));
    }
  }

  #checkRequest(req: Request): void {
    if (req.headers.has("origin")) {
      throw new HttpError(403, "forbidden", "browser requests are not accepted");
    }
    const host = req.headers.get("host") ?? "";
    const hostname = host.replace(/:\d+$/, "");
    if (!LOOPBACK_HOSTS.has(hostname)) throw new HttpError(403, "forbidden", "bad Host header");
    const auth = req.headers.get("authorization") ?? "";
    const presented = new TextEncoder().encode(auth.startsWith("Bearer ") ? auth.slice(7) : "");
    if (!constantTimeEqual(presented, this.#token)) {
      throw new HttpError(401, "unauthorized", "missing or wrong control token");
    }
  }

  async #route(req: Request): Promise<unknown> {
    const url = new URL(req.url);
    const path = url.pathname.startsWith(`${CONTROL_API_PREFIX}/`)
      ? url.pathname.slice(CONTROL_API_PREFIX.length)
      : null;
    const segments = path?.split("/").slice(1) ?? [];
    const gw = this.#opts.gateway;
    const method = req.method;
    const allow = (...methods: string[]) => {
      if (!methods.includes(method))
        throw new HttpError(405, "method_not_allowed", `${method} not allowed`);
    };

    switch (segments[0]) {
      case "status":
        if (segments.length !== 1) break;
        allow("GET");
        return gw.status();

      case "pairing": {
        if (segments.length === 1) {
          allow("POST");
          const body = await readBody(req, OpenPairingBodySchema);
          return gw.openPairing(body.role ?? "owner");
        }
        if (segments.length !== 2) break;
        const windowId = segments[1]!;
        if (!WINDOW_ID_PATTERN.test(windowId)) break;
        allow("GET", "DELETE");
        if (method === "DELETE") {
          if (!gw.cancelPairing(windowId)) throw notFound("no open pairing window with that id");
          return { ok: true };
        }
        return { status: await this.#pairingStatus(windowId, url.searchParams.get("wait")) };
      }

      case "devices": {
        if (segments.length === 1) {
          allow("GET");
          return { devices: gw.listDevices() };
        }
        if (segments.length !== 2 || !DEVICE_ID_PATTERN.test(segments[1]!)) break;
        const id = segments[1]!;
        allow("DELETE", "PATCH");
        if (method === "DELETE") {
          if (!gw.revokeDevice(id)) throw notFound("no device with that id");
          return { ok: true };
        }
        const { name } = await readBody(req, RenameDeviceBodySchema);
        if (!isValidDisplayName(name, DEVICE_NAME_MAX_LENGTH)) {
          throw new HttpError(400, "bad_request", "invalid device name");
        }
        if (!gw.renameDevice(id, name)) throw notFound("no device with that id");
        return { ok: true };
      }

      case "tunnel": {
        if (segments.length !== 1) break;
        allow("GET", "PUT");
        if (method === "GET") return { tunnel: gw.tunnelState() };
        const { enabled } = await readBody(req, TunnelBodySchema);
        const result = await gw.setTunnelEnabled(enabled);
        if (!result.ok) {
          throw new HttpError(
            409,
            result.error,
            result.error === "unavailable"
              ? "no verified cloudflared is available"
              : "this gateway has no tunnel provider",
          );
        }
        return { tunnel: gw.tunnelState() };
      }

      case "stop":
        if (segments.length !== 1) break;
        allow("POST");
        await readBody(req, null);
        // Answer first; the daemon tears down (including this listener) afterwards.
        setTimeout(() => this.#opts.onStop(), 0);
        return { ok: true };
    }
    throw notFound("no such endpoint");
  }

  async #pairingStatus(windowId: string, waitParam: string | null): Promise<ControlPairingStatus> {
    const gw = this.#opts.gateway;
    let status = gw.pairingStatus(windowId);
    if (!status) throw notFound("unknown pairing window");
    if (waitParam === null || status.state !== "open") return toControlPairingStatus(status);
    if (!/^\d{1,6}$/.test(waitParam)) throw new HttpError(400, "bad_request", "invalid wait");
    const waitMs = Math.min(Number(waitParam), CONTROL_MAX_WAIT_MS);
    if (this.#waiters >= CONTROL_MAX_WAITERS) {
      throw new HttpError(429, "too_many_requests", "too many pending waits");
    }
    this.#waiters++;
    try {
      status = (await gw.waitForPairing(windowId, waitMs)) ?? status;
    } finally {
      this.#waiters--;
    }
    return toControlPairingStatus(status);
  }
}

function notFound(message: string): HttpError {
  return new HttpError(404, "not_found", message);
}

function errorResponse(err: HttpError): Response {
  return Response.json({ error: { code: err.code, message: err.message } }, { status: err.status });
}

/**
 * Bodies must be JSON objects (`Content-Type: application/json`), which also
 * keeps HTML forms from posting here. `schema === null` means no body is
 * allowed beyond an empty object.
 */
async function readBody<T extends z.ZodType>(req: Request, schema: T | null): Promise<z.infer<T>> {
  const text = await req.text();
  if (text.length > CONTROL_MAX_BODY_BYTES) {
    throw new HttpError(413, "payload_too_large", "body too large");
  }
  if (text === "" && schema === null) return {} as z.infer<T>;
  const type = req.headers.get("content-type") ?? "";
  if (!/^application\/json(\s*;|$)/i.test(type)) {
    throw new HttpError(400, "bad_request", "expected application/json");
  }
  let json: unknown;
  try {
    json = JSON.parse(text === "" ? "{}" : text);
  } catch {
    throw new HttpError(400, "bad_request", "invalid JSON");
  }
  if (schema === null) {
    if (typeof json === "object" && json !== null && Object.keys(json).length === 0) {
      return {} as z.infer<T>;
    }
    throw new HttpError(400, "bad_request", "unexpected body");
  }
  const parsed = schema.safeParse(json);
  if (!parsed.success) throw new HttpError(400, "bad_request", "invalid request body");
  return parsed.data;
}
