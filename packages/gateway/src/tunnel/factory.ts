import type { GatewayLogger } from "../util/runtime";
import { resolveCloudflared } from "./cloudflared-binary";
import { CloudflareQuickTunnel, type TunnelProvider } from "./tunnel";

/**
 * `GatewayOptions.tunnelFactory` for Cloudflare quick tunnels. Uses
 * cloudflared from PATH or the verified cache and returns null when neither
 * exists; it never downloads (see `downloadCloudflared`).
 */
export function cloudflareTunnelFactory(opts: {
  cacheDir: string;
  logger?: GatewayLogger;
}): () => Promise<TunnelProvider | null> {
  return async () => {
    const binary = await resolveCloudflared({ cacheDir: opts.cacheDir });
    if (!binary) return null;
    opts.logger?.info("using cloudflared", { source: binary.source });
    return new CloudflareQuickTunnel({ binaryPath: binary.path, logger: opts.logger });
  };
}
