import { networkInterfaces, type NetworkInterfaceInfo } from "node:os";
import {
  GATEWAY_MAX_ADDRESSES,
  isRfc1918,
  isTailscaleRange,
  normalizeGatewayAddress,
  parseIPv4,
} from "@repo/protocol";

const unique = (list: string[]): string[] => [...new Set(list)];

export type InterfaceMap = Record<string, NetworkInterfaceInfo[] | undefined>;

/**
 * Container and VM bridges carry RFC 1918 addresses that no other device can
 * reach; advertising them would only waste the 6 address slots.
 */
const VIRTUAL_INTERFACE = /^(docker|br-|veth|virbr|vboxnet|vmnet|cni|flannel|kube|podman|lxc|lxd)/;

export interface AddressInput {
  port: number;
  /** `gateway.hosts` from config.json, used as given (after validation). */
  hosts?: string[];
  /** `wss://…` while the tunnel is up. */
  tunnelUrl?: string | null;
  /** Bind address; a loopback bind advertises no LAN/Tailscale addresses. */
  bind?: string;
  interfaces?: InterfaceMap;
}

/**
 * The section 9 list, in order: LAN IPv4, one Tailscale address, configured
 * hosts, the tunnel. Capped at 6; when over, LAN entries are dropped first
 * so the reachable-from-anywhere entries survive.
 */
export function collectAddresses(input: AddressInput): string[] {
  const interfaces = input.interfaces ?? networkInterfaces();
  const loopbackBind = input.bind !== undefined && /^(127\.|localhost$|::1$)/.test(input.bind);
  const lan: string[] = [];
  let tailscale: string | null = null;
  if (!loopbackBind) {
    for (const [name, infos] of Object.entries(interfaces)) {
      for (const info of infos ?? []) {
        if (info.internal || info.family !== "IPv4") continue;
        const ip = parseIPv4(info.address);
        if (ip === null) continue;
        if (isTailscaleRange(ip)) {
          tailscale ??= `ws://${info.address}:${input.port}`;
        } else if (isRfc1918(ip) && !VIRTUAL_INTERFACE.test(name)) {
          lan.push(`ws://${info.address}:${input.port}`);
        }
      }
    }
  }
  const tail: string[] = [];
  if (tailscale) tail.push(tailscale);
  for (const host of input.hosts ?? []) {
    const normalized = normalizeGatewayAddress(host);
    if (normalized) tail.push(normalized);
  }
  const tunnel = input.tunnelUrl ? normalizeGatewayAddress(input.tunnelUrl) : null;
  if (tunnel) tail.push(tunnel);

  const tailUnique = unique(tail).slice(-GATEWAY_MAX_ADDRESSES);
  const lanUnique = unique(lan).filter((a) => !tailUnique.includes(a));
  return [...lanUnique.slice(0, GATEWAY_MAX_ADDRESSES - tailUnique.length), ...tailUnique];
}

/**
 * Recomputes the list on an interval (network changes have no portable
 * event) and reports only real changes.
 */
export class AddressMonitor {
  #current: string[];
  #timer: ReturnType<typeof setInterval> | null = null;
  readonly #listeners = new Set<(addresses: string[]) => void>();

  constructor(
    private readonly compute: () => string[],
    intervalMs = 5000,
  ) {
    this.#current = compute();
    this.#timer = setInterval(() => this.refresh(), intervalMs);
    this.#timer.unref?.();
  }

  get addresses(): string[] {
    return [...this.#current];
  }

  onChange(listener: (addresses: string[]) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  refresh(): void {
    const next = this.compute();
    if (next.length === this.#current.length && next.every((a, i) => a === this.#current[i]))
      return;
    this.#current = next;
    for (const l of this.#listeners) l([...next]);
  }

  stop(): void {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
    this.#listeners.clear();
  }
}
