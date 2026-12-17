import { z } from "zod";
import { isValidGatewayAddress, normalizeGatewayAddress } from "./gateway-address";
import {
  DEVICE_NAME_MAX_LENGTH,
  GATEWAY_ACCESS,
  GATEWAY_ERROR_CODES,
  GATEWAY_MAX_ADDRESSES,
  GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  GATEWAY_NAME_MAX_LENGTH,
  GATEWAY_PROTOCOL_VERSION,
  GATEWAY_ROLES,
} from "./gateway-constants";
import { isValidDisplayName } from "./gateway-encoding";
import { MAX_ERROR_MESSAGE_LENGTH, WrapperMessageSchema, type WrapperMessage } from "./messages";
import { SessionIdSchema } from "./session";

/**
 * Control messages of the gateway protocol (`GATEWAY.md` section 4). They
 * travel inside the encrypted channel and are told apart from session frames
 * by a string `t` instead of `type`. Unknown fields are stripped on parse.
 */

export const DEVICE_ID_PATTERN = /^dev_[A-Za-z0-9_-]{12}$/;
export const GATEWAY_ID_PATTERN = /^gw_[A-Za-z0-9_-]{12}$/;
/** 32 random bytes as base64url without padding. */
export const DEVICE_TOKEN_PATTERN = /^[A-Za-z0-9_-]{42}[AEIMQUYcgkosw048]$/;
const PLATFORM_PATTERN = /^[a-z][a-z0-9-]{0,15}$/;

const MessageIdSchema = z.number().int().min(0).max(Number.MAX_SAFE_INTEGER).optional();
export const DeviceIdSchema = z.string().regex(DEVICE_ID_PATTERN);
export const GatewayIdSchema = z.string().regex(GATEWAY_ID_PATTERN);
export const DeviceTokenSchema = z.string().regex(DEVICE_TOKEN_PATTERN);
export const GatewayRoleSchema = z.enum(GATEWAY_ROLES);
export const GatewayAccessSchema = z.enum(GATEWAY_ACCESS);
export const GatewayErrorCodeSchema = z.enum(GATEWAY_ERROR_CODES);

export const DeviceNameSchema = z
  .string()
  .refine((name) => isValidDisplayName(name, DEVICE_NAME_MAX_LENGTH), "invalid device name");
export const GatewayNameSchema = z
  .string()
  .refine((name) => isValidDisplayName(name, GATEWAY_NAME_MAX_LENGTH), "invalid gateway name");
export const DevicePlatformSchema = z.string().regex(PLATFORM_PATTERN);

/** Addresses are normalised on parse so stored lists compare by string equality. */
export const GatewayAddressSchema = z
  .string()
  .refine(isValidGatewayAddress, "invalid address")
  .transform((address) => normalizeGatewayAddress(address)!);
export const GatewayAddressListSchema = z.array(GatewayAddressSchema).max(GATEWAY_MAX_ADDRESSES);

export const DeviceInfoSchema = z.object({
  name: DeviceNameSchema,
  platform: DevicePlatformSchema,
  app: z.string().min(1).max(32).optional(),
});
export type DeviceInfo = z.infer<typeof DeviceInfoSchema>;

export const GatewayInfoSchema = z.object({
  id: GatewayIdSchema,
  name: GatewayNameSchema,
  version: z.string().min(1).max(32),
  protocol: z.literal(GATEWAY_PROTOCOL_VERSION),
});
export type GatewayInfo = z.infer<typeof GatewayInfoSchema>;

export const GatewaySessionSchema = z.object({
  id: SessionIdSchema,
  title: z.string().max(256),
  shell: z.string().max(1024),
  cwd: z.string().max(4096),
  createdAt: z.string().max(64),
  access: GatewayAccessSchema,
});
export type GatewaySession = z.infer<typeof GatewaySessionSchema>;

// ── device → gateway ───────────────────────────────────────────────────────

export const PairMessageSchema = z.object({
  t: z.literal("pair"),
  id: MessageIdSchema,
  code: z.string().min(1).max(32),
  device: DeviceInfoSchema,
});
export type PairMessage = z.infer<typeof PairMessageSchema>;

export const AuthMessageSchema = z.object({
  t: z.literal("auth"),
  id: MessageIdSchema,
  deviceId: DeviceIdSchema,
  token: DeviceTokenSchema,
});
export type AuthMessage = z.infer<typeof AuthMessageSchema>;

export const SessionsListMessageSchema = z.object({
  t: z.literal("sessions.list"),
  id: MessageIdSchema,
});
export const SessionsWatchMessageSchema = z.object({
  t: z.literal("sessions.watch"),
  id: MessageIdSchema,
});
export const SessionsUnwatchMessageSchema = z.object({
  t: z.literal("sessions.unwatch"),
  id: MessageIdSchema,
});
export const SessionOpenMessageSchema = z.object({
  t: z.literal("session.open"),
  id: MessageIdSchema,
  sessionId: SessionIdSchema,
});

// ── either direction ───────────────────────────────────────────────────────

export const PingMessageSchema = z.object({ t: z.literal("ping"), id: MessageIdSchema });
export const PongMessageSchema = z.object({ t: z.literal("pong"), id: MessageIdSchema });

// ── gateway → device ───────────────────────────────────────────────────────

export const PairedMessageSchema = z.object({
  t: z.literal("paired"),
  id: MessageIdSchema,
  deviceId: DeviceIdSchema,
  token: DeviceTokenSchema,
  role: GatewayRoleSchema,
  gateway: GatewayInfoSchema,
  addresses: GatewayAddressListSchema,
});
export type PairedMessage = z.infer<typeof PairedMessageSchema>;

export const ReadyMessageSchema = z.object({
  t: z.literal("ready"),
  id: MessageIdSchema,
  role: GatewayRoleSchema,
  gateway: GatewayInfoSchema,
  addresses: GatewayAddressListSchema,
});
export type ReadyMessage = z.infer<typeof ReadyMessageSchema>;

export const SessionsMessageSchema = z.object({
  t: z.literal("sessions"),
  id: MessageIdSchema,
  sessions: z.array(GatewaySessionSchema).max(1024),
});
export type SessionsMessage = z.infer<typeof SessionsMessageSchema>;

export const SessionReadyMessageSchema = z.object({
  t: z.literal("session.ready"),
  id: MessageIdSchema,
  sessionId: SessionIdSchema,
  access: GatewayAccessSchema,
});
export type SessionReadyMessage = z.infer<typeof SessionReadyMessageSchema>;

export const AddressesMessageSchema = z.object({
  t: z.literal("addresses"),
  id: MessageIdSchema,
  addresses: GatewayAddressListSchema,
});
export type AddressesMessage = z.infer<typeof AddressesMessageSchema>;

export const GatewayErrorMessageSchema = z.object({
  t: z.literal("error"),
  id: MessageIdSchema,
  code: GatewayErrorCodeSchema,
  message: z.string().max(MAX_ERROR_MESSAGE_LENGTH),
});
export type GatewayErrorMessage = z.infer<typeof GatewayErrorMessageSchema>;

/** Messages a device may send. */
export const DeviceControlMessageSchema = z.discriminatedUnion("t", [
  PairMessageSchema,
  AuthMessageSchema,
  SessionsListMessageSchema,
  SessionsWatchMessageSchema,
  SessionsUnwatchMessageSchema,
  SessionOpenMessageSchema,
  PingMessageSchema,
  PongMessageSchema,
]);
export type DeviceControlMessage = z.infer<typeof DeviceControlMessageSchema>;

/** Messages a gateway may send. */
export const GatewayControlMessageSchema = z.discriminatedUnion("t", [
  PairedMessageSchema,
  ReadyMessageSchema,
  SessionsMessageSchema,
  SessionReadyMessageSchema,
  AddressesMessageSchema,
  GatewayErrorMessageSchema,
  PingMessageSchema,
  PongMessageSchema,
]);
export type GatewayControlMessage = z.infer<typeof GatewayControlMessageSchema>;

export type ControlMessage = DeviceControlMessage | GatewayControlMessage;

// ── codec ──────────────────────────────────────────────────────────────────

/**
 * Result of classifying one decrypted logical message (section 3.3).
 *
 * - `control`: has a string `t` and matched the schema for the expected direction.
 * - `invalid-control`: has a string `t` but failed validation; answer `bad_request`.
 * - `session`: has a string `type` and is a valid `WrapperMessage`.
 * - `invalid-session`: has a string `type` but is not a valid `WrapperMessage`.
 * - `protocol-error`: not UTF-8, not JSON, not an object, too big, or both/neither
 *   of `t` and `type`; close with `4002`.
 */
export type ClassifiedMessage<C> =
  | { kind: "control"; message: C }
  | { kind: "invalid-control"; t: string; id?: number }
  | { kind: "session"; frame: WrapperMessage }
  | { kind: "invalid-session" }
  | { kind: "protocol-error"; reason: string };

// `ignoreBOM: true` keeps a leading BOM in the text so JSON.parse rejects it.
const strictUtf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const utf8 = new TextEncoder();

function classify<C>(
  bytes: Uint8Array,
  schema: z.ZodType<C>,
  maxBytes: number,
): ClassifiedMessage<C> {
  if (bytes.byteLength > maxBytes) return { kind: "protocol-error", reason: "too large" };
  let text: string;
  try {
    text = strictUtf8.decode(bytes);
  } catch {
    return { kind: "protocol-error", reason: "invalid utf-8" };
  }
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return { kind: "protocol-error", reason: "invalid json" };
  }
  if (typeof json !== "object" || json === null || Array.isArray(json)) {
    return { kind: "protocol-error", reason: "not an object" };
  }
  const record = json as Record<string, unknown>;
  const hasT = typeof record.t === "string";
  const hasType = typeof record.type === "string";
  if (hasT === hasType) return { kind: "protocol-error", reason: "ambiguous message kind" };
  if (hasT) {
    const parsed = schema.safeParse(json);
    if (parsed.success) return { kind: "control", message: parsed.data };
    const id = record.id;
    return {
      kind: "invalid-control",
      t: (record.t as string).slice(0, 64),
      ...(typeof id === "number" && Number.isSafeInteger(id) && id >= 0 ? { id } : {}),
    };
  }
  const frame = WrapperMessageSchema.safeParse(json);
  return frame.success ? { kind: "session", frame: frame.data } : { kind: "invalid-session" };
}

/** Classify a logical message received by the gateway (sent by a device). */
export function classifyDeviceMessage(
  bytes: Uint8Array,
  maxBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
): ClassifiedMessage<DeviceControlMessage> {
  return classify(bytes, DeviceControlMessageSchema, maxBytes);
}

/** Classify a logical message received by a device (sent by the gateway). */
export function classifyGatewayMessage(
  bytes: Uint8Array,
  maxBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
): ClassifiedMessage<GatewayControlMessage> {
  return classify(bytes, GatewayControlMessageSchema, maxBytes);
}

/** Parse a control message sent by a device from JSON text or bytes. Null on any failure. */
export function parseDeviceControlMessage(raw: string | Uint8Array): DeviceControlMessage | null {
  const result = classifyDeviceMessage(typeof raw === "string" ? utf8.encode(raw) : raw);
  return result.kind === "control" ? result.message : null;
}

/** Parse a control message sent by a gateway from JSON text or bytes. Null on any failure. */
export function parseGatewayControlMessage(raw: string | Uint8Array): GatewayControlMessage | null {
  const result = classifyGatewayMessage(typeof raw === "string" ? utf8.encode(raw) : raw);
  return result.kind === "control" ? result.message : null;
}

/** JSON text of a control message. */
export function encodeControlMessage(message: ControlMessage): string {
  return JSON.stringify(message);
}
