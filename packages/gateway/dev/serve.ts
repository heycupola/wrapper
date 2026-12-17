/**
 * Dev harness: a real gateway with fake shared sessions, for building and
 * testing a device client (the iOS app) without the CLI.
 *
 *   bun run dev                      # in packages/gateway
 *   bun run dev --view-only          # pair as a viewer
 *   bun run dev --tunnel             # also expose a Cloudflare quick tunnel
 *   bun run dev --data-dir ~/.wrapper-dev   # keep identity and devices between runs
 *
 * Run with --help for every flag.
 */
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { GATEWAY_DEFAULT_DEV_PORT, type GatewayRole } from "@repo/protocol";
import {
  CLOUDFLARED_VERSION,
  RegistrySessionSource,
  cloudflaredPlatform,
  cloudflareTunnelFactory,
  downloadCloudflared,
  renderTerminalQr,
  resolveCloudflared,
  runGatewayDaemon,
  type GatewayDaemon,
  type GatewayLogger,
  type PairingTicket,
} from "../index";
import {
  registryRecordFor,
  startFakeSessionHost,
  writeRegistry,
  type FakeSessionHost,
  type RegistryRecord,
} from "./fake-session-host";

const HELP = `Wrapper gateway dev harness

Starts a gateway with fake shared sessions and opens a pairing window.

Options:
  --port <n>             Public port (default ${GATEWAY_DEFAULT_DEV_PORT}; 0 = any free port)
  --view-only            Pair as a viewer instead of an owner
  --sessions <1|2>       Number of fake shared sessions (default 2)
  --tunnel               Also open a Cloudflare quick tunnel (needs cloudflared)
  --download-cloudflared With --tunnel: download the pinned cloudflared ${CLOUDFLARED_VERSION}
                         if none is on PATH (verified by SHA-256)
  --cache-dir <dir>      Where a downloaded cloudflared is kept
                         (default: <tmp>/wrapper-gateway-dev-cache)
  --host <url>           Extra address to advertise (repeatable), e.g. ws://my-mac.local:${GATEWAY_DEFAULT_DEV_PORT}
  --data-dir <dir>       Keep identity.json and devices.json here so paired devices
                         survive restarts (default: a fresh temp dir every run)
  --verbose              Debug logging
  -h, --help             This text
`;

const { values: args } = parseArgs({
  options: {
    port: { type: "string" },
    "view-only": { type: "boolean", default: false },
    sessions: { type: "string", default: "2" },
    tunnel: { type: "boolean", default: false },
    "download-cloudflared": { type: "boolean", default: false },
    "cache-dir": { type: "string" },
    host: { type: "string", multiple: true, default: [] },
    "data-dir": { type: "string" },
    verbose: { type: "boolean", default: false },
    help: { type: "boolean", short: "h", default: false },
  },
});

if (args.help) {
  process.stdout.write(HELP);
  process.exit(0);
}

const port = args.port === undefined ? GATEWAY_DEFAULT_DEV_PORT : Number(args.port);
const sessionCount = Number(args.sessions);
if (!Number.isInteger(port) || port < 0 || port > 65_535) fail("--port must be 0-65535");
if (sessionCount !== 1 && sessionCount !== 2) fail("--sessions must be 1 or 2");

const tty = process.stdout.isTTY === true;
const useColor = tty && !process.env.NO_COLOR;
const bold = (s: string) => (useColor ? `\u001b[1m${s}\u001b[0m` : s);
const dim = (s: string) => (useColor ? `\u001b[2m${s}\u001b[0m` : s);
const green = (s: string) => (useColor ? `\u001b[32m${s}\u001b[0m` : s);
const yellow = (s: string) => (useColor ? `\u001b[33m${s}\u001b[0m` : s);

function fail(message: string): never {
  process.stderr.write(`error: ${message}\n\n${HELP}`);
  process.exit(2);
}

/** The gateway never passes secrets to its logger, so fields are safe to print. */
const logger: GatewayLogger = {
  debug: (msg, fields) => args.verbose && log(dim(`· ${msg}`), fields),
  info: (msg, fields) => log(dim(`· ${msg}`), fields),
  warn: (msg, fields) => log(yellow(`! ${msg}`), fields),
  error: (msg, fields) => log(yellow(`✗ ${msg}`), fields),
};
function log(msg: string, fields?: Record<string, unknown>) {
  const extra = fields && Object.keys(fields).length > 0 ? ` ${dim(JSON.stringify(fields))}` : "";
  process.stdout.write(`${msg}${extra}\n`);
}

// ── directories ────────────────────────────────────────────────────────────
const root = mkdtempSync(join(tmpdir(), "wrapper-gateway-dev-"));
const dataDir = args["data-dir"] ?? join(root, "config", "gateway");
const stateDir = join(root, "state");
const registryPath = join(stateDir, "sessions.json");
const cacheDir = args["cache-dir"] ?? join(tmpdir(), "wrapper-gateway-dev-cache");

// ── cloudflared (only downloaded on explicit request) ─────────────────────
if (args.tunnel && !(await resolveCloudflared({ cacheDir }))) {
  if (!args["download-cloudflared"]) {
    fail(
      `--tunnel needs cloudflared. Install it (brew install cloudflared), or pass ` +
        `--download-cloudflared to fetch the pinned ${CLOUDFLARED_VERSION} into ${cacheDir}.`,
    );
  }
  if (!cloudflaredPlatform()) fail(`no pinned cloudflared for ${process.platform}/${process.arch}`);
  log(`Downloading cloudflared ${CLOUDFLARED_VERSION} into ${cacheDir} …`);
  await downloadCloudflared({ cacheDir });
  log(green("✓ cloudflared downloaded and verified"));
}

// ── fake sessions ─────────────────────────────────────────────────────────
const hosts: FakeSessionHost[] = [];
const records: RegistryRecord[] = [];
hosts.push(
  startFakeSessionHost({
    replay:
      "Welcome to the Wrapper dev harness.\r\n" +
      "This fake terminal echoes what you type and answers each line.\r\n$ ",
  }),
);
records.push(registryRecordFor(hosts[0]!, { label: "echo", cwd: "/Users/dev/projects/demo" }));
let ticker: ReturnType<typeof setInterval> | null = null;
if (sessionCount === 2) {
  const logs = startFakeSessionHost({ echo: false, replay: "Streaming a line every 2 s.\r\n" });
  hosts.push(logs);
  records.push(registryRecordFor(logs, { label: "logs", shell: "/bin/bash", cwd: "/var/log" }));
  let n = 0;
  ticker = setInterval(() => {
    n++;
    logs.output(`\u001b[36m${new Date().toISOString()}\u001b[0m tick ${n}\r\n`);
  }, 2000);
}
writeRegistry(registryPath, records);
const sessions = new RegistrySessionSource({ path: registryPath, logger });

// ── gateway ───────────────────────────────────────────────────────────────
let daemon: GatewayDaemon;
try {
  daemon = await runGatewayDaemon({
    stateDir,
    dataDir,
    port,
    name: "Wrapper dev harness",
    version: "0.0.0-dev",
    sessions,
    // The iOS simulator shares the Mac's network stack, so loopback works there.
    hosts: [...args.host, `ws://127.0.0.1:${port || 0}`].filter((h) => !h.endsWith(":0")),
    tunnelFactory: cloudflareTunnelFactory({ cacheDir, logger }),
    tunnelEnabled: args.tunnel,
    idleExitMs: Number.POSITIVE_INFINITY,
    logger,
  });
} catch (err) {
  await cleanup();
  fail(err instanceof Error ? err.message : String(err));
}
const gateway = daemon.gateway;

if (args.tunnel) {
  log("Waiting for the tunnel (up to 30 s) …");
  const deadline = Date.now() + 30_000;
  while (gateway.tunnelState().status !== "running" && Date.now() < deadline) await Bun.sleep(250);
  const t = gateway.tunnelState();
  if (t.status === "running") log(green(`✓ tunnel up: ${t.url}`));
  else log(yellow(`! tunnel not up yet (${t.status}${t.error ? `: ${t.error}` : ""}); continuing`));
}

const role: GatewayRole = args["view-only"] ? "viewer" : "owner";
let currentWindow: string | null = null;

function printBanner() {
  const s = gateway.status();
  process.stdout.write(`
${bold("Wrapper gateway dev harness")}
  gateway id   ${s.gatewayId}
  public key   ${s.publicKey}
  listening    0.0.0.0:${s.port}   (data: ${dataDir})
  addresses    ${s.addresses.length > 0 ? s.addresses.join("\n               ") : yellow("none – pairing is impossible")}
  tunnel       ${s.tunnel.status}${s.tunnel.url ? ` ${s.tunnel.url}` : ""}

${bold("Shared sessions")}
${s.sessions.map((x) => `  ${x.id}  ${x.title.padEnd(6)}  ${x.cwd}${x.guestInput ? "  (guest typing on)" : ""}`).join("\n") || "  none"}
`);
}

function printTicket(t: PairingTicket) {
  const qr = renderTerminalQr(t.uri, { color: useColor });
  process.stdout.write(`
${bold(`Pair a device (${t.role})`)} – scan with the Wrapper app:

${qr}

  code      ${bold(t.formattedCode)}   (type it if scanning fails; case and dash don't matter)
  expires   ${new Date(t.expiresAt).toLocaleTimeString()} (5 minutes, single use, 5 wrong codes close it)
  uri       ${t.uri}

  Simulator: xcrun simctl openurl booted '${t.uri}'
`);
}

function openPairing(r: GatewayRole) {
  let ticket: PairingTicket;
  try {
    ticket = gateway.openPairing(r);
  } catch (err) {
    log(yellow(`! cannot open a pairing window: ${err instanceof Error ? err.message : err}`));
    return;
  }
  currentWindow = ticket.windowId;
  printTicket(ticket);
  void (async () => {
    for (;;) {
      const status = await gateway.waitForPairing(ticket.windowId, 60_000);
      if (currentWindow !== ticket.windowId || !status) return;
      if (status.state === "open") continue;
      currentWindow = null;
      if (status.state === "paired") {
        const device = gateway.listDevices().find((d) => d.id === status.deviceId);
        log(
          green(
            `✓ paired: ${device?.name ?? status.deviceId} (${device?.role}, ${device?.platform})`,
          ),
        );
      } else {
        log(yellow(`! pairing window ${status.state}`));
      }
      log(dim("Press p to open a new pairing window."));
      return;
    }
  })();
}

const guest = new Set<string>();
const unshared = new Set<string>();
function publishRegistry() {
  writeRegistry(
    registryPath,
    records.map((r) => ({ ...r, shared: !unshared.has(r.id), guestInput: guest.has(r.id) })),
  );
  sessions.refresh();
}

function printKeys() {
  process.stdout.write(`
${bold("Keys")}  p pair (owner)   v pair (viewer)   g toggle guest typing on "echo"
      u unshare/reshare "echo"   o write output to "echo"   e end "logs"
      d devices   r revoke all devices   s status   t toggle tunnel   q quit
`);
}

async function onKey(key: string) {
  const echo = records[0]!;
  switch (key) {
    case "p":
      return openPairing("owner");
    case "v":
      return openPairing("viewer");
    case "g":
      if (guest.has(echo.id)) guest.delete(echo.id);
      else guest.add(echo.id);
      publishRegistry();
      return log(`guest typing on "echo": ${guest.has(echo.id) ? "on" : "off"}`);
    case "u":
      if (unshared.has(echo.id)) unshared.delete(echo.id);
      else unshared.add(echo.id);
      publishRegistry();
      return log(
        `"echo" is now ${unshared.has(echo.id) ? "unshared (channels closed 4011)" : "shared"}`,
      );
    case "o":
      hosts[0]!.output(
        `\r\n\u001b[35m[harness]\u001b[0m output at ${new Date().toLocaleTimeString()}\r\n$ `,
      );
      return;
    case "e": {
      const logs = hosts[1];
      if (!logs) return log("no second session (--sessions 2)");
      if (ticker) clearInterval(ticker);
      ticker = null;
      logs.end(0);
      records.splice(1, 1);
      publishRegistry();
      return log(`"logs" ended (session.closed, then 4001)`);
    }
    case "d": {
      const devices = gateway.listDevices();
      if (devices.length === 0) return log("no paired devices");
      for (const d of devices) {
        log(
          `  ${d.id}  ${d.name}  ${d.role}  ${d.platform}  channels=${d.channels}  last seen ${d.lastSeenAt}`,
        );
      }
      return;
    }
    case "r":
      for (const d of gateway.listDevices()) gateway.revokeDevice(d.id);
      return log("all devices revoked (channels closed 4012)");
    case "s":
      return printBanner();
    case "t": {
      const enable = !gateway.tunnelState().enabled;
      const result = await gateway.setTunnelEnabled(enable);
      return log(result.ok ? `tunnel ${enable ? "starting" : "off"}` : `tunnel ${result.error}`);
    }
    case "q":
    case "\u0003":
      return void daemon.stop("signal");
    case "?":
    case "h":
      return printKeys();
  }
}

printBanner();
openPairing(role);
if (process.stdin.isTTY) {
  printKeys();
  process.stdin.setRawMode(true);
  process.stdin.setEncoding("utf8");
  process.stdin.on("data", (chunk: string) => {
    for (const key of chunk) void onKey(key);
  });
} else {
  log(dim("stdin is not a terminal: keyboard controls are off. Stop with Ctrl+C / SIGTERM."));
}

async function cleanup() {
  if (ticker) clearInterval(ticker);
  for (const h of hosts) await h.stop();
  rmSync(root, { recursive: true, force: true });
}

const reason = await daemon.done;
if (process.stdin.isTTY) process.stdin.setRawMode(false);
log(`gateway stopped (${reason})`);
await cleanup();
process.exit(0);
