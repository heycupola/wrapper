import { GATEWAY_ROLES } from "@repo/protocol";
import { z } from "zod";

/**
 * Local control API shared by the server and the typed client. It is
 * documented in GATEWAY.md section 12 and is never exposed beyond
 * 127.0.0.1: it is how the CLI talks to its own gateway process.
 */

export const CONTROL_API_PREFIX = "/v1";
/** Longest a `?wait=` long poll may hold a request. */
export const CONTROL_MAX_WAIT_MS = 60_000;
export const CONTROL_MAX_BODY_BYTES = 4096;
export const CONTROL_MAX_WAITERS = 16;

export const ControlErrorCodes = [
  "unauthorized",
  "forbidden",
  "not_found",
  "method_not_allowed",
  "bad_request",
  "payload_too_large",
  "too_many_requests",
  "no_addresses",
  "not_configured",
  "unavailable",
  "internal",
] as const;
export type ControlErrorCode = (typeof ControlErrorCodes)[number];

export const ControlErrorBodySchema = z.object({
  error: z.object({ code: z.enum(ControlErrorCodes), message: z.string().max(512) }),
});

export const OpenPairingBodySchema = z.strictObject({ role: z.enum(GATEWAY_ROLES).optional() });
export const RenameDeviceBodySchema = z.strictObject({ name: z.string() });
export const TunnelBodySchema = z.strictObject({ enabled: z.boolean() });

export const WINDOW_ID_PATTERN = /^pw_[A-Za-z0-9_-]{1,32}$/;

/** Pairing window state as the control API reports it (times as ISO 8601). */
export type ControlPairingStatus =
  | { state: "open"; expiresAt: string }
  | { state: "paired"; deviceId: string }
  | { state: "expired" }
  | { state: "cancelled" }
  | { state: "invalidated" };
