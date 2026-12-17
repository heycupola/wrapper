import { GATEWAY_MAX_ADDRESS_LENGTH } from "./gateway-constants";

/**
 * A gateway address (section 2) is a `ws://` or `wss://` base URL without a
 * path. Returns the canonical form or null.
 *
 * Canonical form: lowercase scheme and host, no default port, no trailing
 * slash. Userinfo, path, query and fragment are rejected rather than dropped
 * so a crafted address cannot smuggle extra meaning past a reviewer.
 */
export function normalizeGatewayAddress(input: string): string | null {
  if (typeof input !== "string" || input.length === 0) return null;
  if (input.length > GATEWAY_MAX_ADDRESS_LENGTH) return null;
  if (/[\s\\]/.test(input)) return null;
  const match = /^(wss?):\/\/([^/?#]+)\/?$/i.exec(input);
  if (!match) return null;
  let url: URL;
  try {
    url = new URL(input);
  } catch {
    return null;
  }
  if (url.protocol !== "ws:" && url.protocol !== "wss:") return null;
  if (url.username || url.password) return null;
  if (url.pathname !== "/" && url.pathname !== "") return null;
  if (url.search || url.hash) return null;
  if (!url.hostname) return null;
  const port = url.port ? `:${url.port}` : "";
  return `${url.protocol}//${url.hostname}${port}`;
}

export function isValidGatewayAddress(input: string): boolean {
  return normalizeGatewayAddress(input) !== null;
}

/** The WebSocket URL a client dials for an address. */
export function gatewayChannelUrl(address: string): string {
  return `${address}/v1/channel`;
}

/** Parses dotted-quad IPv4 into a 32-bit number, or null. */
export function parseIPv4(host: string): number | null {
  const parts = host.split(".");
  if (parts.length !== 4) return null;
  let value = 0;
  for (const part of parts) {
    if (!/^(0|[1-9]\d{0,2})$/.test(part)) return null;
    const n = Number(part);
    if (n > 255) return null;
    value = value * 256 + n;
  }
  return value;
}

function inCidr(ip: number, base: string, bits: number): boolean {
  const b = parseIPv4(base)!;
  const size = 2 ** (32 - bits);
  return Math.floor(ip / size) === Math.floor(b / size);
}

/** RFC 1918 private ranges. */
export function isRfc1918(ip: number): boolean {
  return inCidr(ip, "10.0.0.0", 8) || inCidr(ip, "172.16.0.0", 12) || inCidr(ip, "192.168.0.0", 16);
}

/** `100.64.0.0/10`: carrier-grade NAT space, which Tailscale uses for node addresses. */
export function isTailscaleRange(ip: number): boolean {
  return inCidr(ip, "100.64.0.0", 10);
}

export function isLoopbackIPv4(ip: number): boolean {
  return inCidr(ip, "127.0.0.0", 8);
}

export type AddressClass = "private" | "public";

/**
 * Section 9 connection strategy: private addresses are dialled immediately,
 * the rest after a short delay. Classification looks at the host only: RFC
 * 1918, `100.64.0.0/10`, `*.local`, and loopback are private; anything else
 * (including every tunnel hostname) is public.
 */
export function classifyGatewayAddress(address: string): AddressClass {
  const normalized = normalizeGatewayAddress(address);
  if (!normalized) return "public";
  const host = new URL(normalized).hostname;
  if (host === "localhost" || host.endsWith(".local")) return "private";
  const ip = parseIPv4(host);
  if (ip === null) return host === "[::1]" ? "private" : "public";
  return isRfc1918(ip) || isTailscaleRange(ip) || isLoopbackIPv4(ip) ? "private" : "public";
}
