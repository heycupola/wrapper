/**
 * @repo/gateway: Wrapper's local-first gateway (packages/protocol/GATEWAY.md).
 *
 * The CLI uses four entry points:
 * - `runGatewayDaemon` as the body of `wrapper gateway run`;
 * - `ensureGatewayRunning` / `isGatewayRunning` plus `GatewayControlClient`
 *   for `share`, `pair`, `devices` and `gateway status|stop`;
 * - `connectGateway` for `wrapper remote` / `attach --remote`;
 * - `renderTerminalQr` to show pairing URIs.
 *
 * Noise, framing and the server internals are deliberately not exported:
 * nothing outside this package should speak the wire format by hand.
 */

// Gateway process
export {
  runGatewayDaemon,
  isGatewayRunning,
  ensureGatewayRunning,
  GatewayStartError,
  type GatewayDaemon,
  type GatewayDaemonOptions,
  type DaemonExitReason,
  type RunningGateway,
} from "./src/lifecycle/daemon";
export {
  readGatewayState,
  gatewayStatePath,
  GatewayAlreadyRunningError,
  GATEWAY_STATE_FILE,
  type GatewayStateFile,
} from "./src/lifecycle/state-file";
export {
  startGateway,
  accessFor,
  Gateway,
  GatewayError,
  DEFAULT_GATEWAY_LIMITS,
  type GatewayOptions,
  type GatewayLimits,
  type GatewayStatus,
  type PairingTicket,
  type ConnectedDeviceSummary,
  type TunnelToggleResult,
} from "./src/server/gateway";

// Local control API (GATEWAY.md section 12)
export {
  GatewayControlClient,
  GatewayControlError,
  type GatewayControlClientOptions,
  type TunnelInfo,
} from "./src/control/control-client";
export type { ControlErrorCode, ControlPairingStatus } from "./src/control/control-api";

// Shared sessions
export {
  RegistrySessionSource,
  type RegistrySessionSourceOptions,
} from "./src/sessions/registry-source";
export {
  StaticSessionSource,
  sessionTitle,
  type SessionSource,
  type SharedSession,
  type SessionChange,
} from "./src/sessions/session-source";

// Identity and devices. Use the stores directly only while no gateway is
// running (e.g. `wrapper devices` with the gateway stopped); otherwise go
// through the control API so the running process stays the single writer.
export { loadOrCreateIdentity, IdentityError, type GatewayIdentity } from "./src/store/identity";
export { DeviceStore, type DeviceSummary } from "./src/store/devices";

// Remote access
export {
  CloudflareQuickTunnel,
  type CloudflareQuickTunnelOptions,
  type TunnelProvider,
  type TunnelState,
  type TunnelStatus,
} from "./src/tunnel/tunnel";
export { cloudflareTunnelFactory } from "./src/tunnel/factory";
export {
  resolveCloudflared,
  downloadCloudflared,
  cloudflaredPlatform,
  cachedCloudflaredPath,
  CloudflaredDownloadError,
  type CloudflaredLocation,
  type DownloadOptions,
} from "./src/tunnel/cloudflared-binary";
export { CLOUDFLARED_VERSION, type CloudflaredPlatform } from "./src/tunnel/cloudflared-release";

// Device side
export {
  connectGateway,
  GatewayConnection,
  GatewayClientError,
  type ConnectOptions,
  type GatewayClientOptions,
  type DeviceCredentials,
  type CloseInfo,
} from "./src/client/gateway-client";

// Terminal output
export { renderTerminalQr, type TerminalQrOptions } from "./src/qr/terminal-qr";

// Logging
export { silentLogger, type GatewayLogger } from "./src/util/runtime";
