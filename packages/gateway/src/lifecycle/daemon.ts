import { GATEWAY_IDLE_EXIT_MS, encodeBase64Url } from "@repo/protocol";
import { ControlServer } from "../control/control-server";
import { GatewayControlClient } from "../control/control-client";
import { randomBytes } from "../crypto/primitives";
import { Gateway, type GatewayOptions } from "../server/gateway";
import { ensureSecureDir, safeUnlink } from "../store/secure-files";
import { errorMessage, isPidAlive, silentLogger, sleep } from "../util/runtime";
import {
  acquireGatewayLock,
  gatewayStatePath,
  readGatewayState,
  removeGatewayState,
  writeGatewayState,
  type GatewayStateFile,
} from "./state-file";

export type DaemonExitReason = "idle" | "signal" | "requested";

export interface GatewayDaemonOptions extends GatewayOptions {
  /** `<state>`: gateway.json and the lock live here. */
  stateDir: string;
  /** Section 10: exit this long after the gateway becomes idle. Default 60 s; Infinity never exits. */
  idleExitMs?: number;
  /** Control listener port; default 0 (any free port, published in gateway.json). */
  controlPort?: number;
  /** Stop on SIGINT/SIGTERM/SIGHUP. Default true; tests turn it off. */
  handleSignals?: boolean;
}

export interface GatewayDaemon {
  readonly gateway: Gateway;
  readonly control: ControlServer;
  readonly state: GatewayStateFile;
  /** Resolves once everything is torn down and gateway.json is removed. */
  readonly done: Promise<DaemonExitReason>;
  stop(reason?: DaemonExitReason): Promise<DaemonExitReason>;
}

const SIGNALS = ["SIGINT", "SIGTERM", "SIGHUP"] as const;

/**
 * Body of `wrapper gateway run`. Refuses to start while another gateway is
 * alive, publishes `<state>/gateway.json` once both listeners are up, exits
 * after `idleExitMs` of idleness, on a signal or on `POST /v1/stop`, and
 * always removes the state file and lock on the way out. The caller exits
 * the process when `done` resolves.
 */
export async function runGatewayDaemon(opts: GatewayDaemonOptions): Promise<GatewayDaemon> {
  const log = opts.logger ?? silentLogger;
  ensureSecureDir(opts.stateDir);
  const releaseLock = acquireGatewayLock(opts.stateDir);

  let gateway: Gateway | null = null;
  let control: ControlServer | null = null;
  let state: GatewayStateFile;
  // Late-bound so the control listener can request a stop before setup finishes.
  let requestStop: (reason: DaemonExitReason) => void = () => undefined;
  try {
    // A leftover file from a crashed run would point clients at a dead port.
    if (readGatewayState(opts.stateDir)) safeUnlink(gatewayStatePath(opts.stateDir));
    gateway = await Gateway.start(opts);
    const token = encodeBase64Url(randomBytes(32));
    control = new ControlServer({
      gateway,
      token,
      port: opts.controlPort ?? 0,
      logger: log,
      onStop: () => requestStop("requested"),
    });
    state = {
      pid: process.pid,
      port: gateway.port,
      startedAt: new Date().toISOString(),
      version: opts.version,
      controlPort: control.port,
      controlToken: token,
    };
    writeGatewayState(opts.stateDir, state);
  } catch (err) {
    await control?.stop();
    await gateway?.stop();
    releaseLock();
    throw err;
  }

  const gw = gateway;
  const ctl = control;
  const idleExitMs = opts.idleExitMs ?? GATEWAY_IDLE_EXIT_MS;
  let idleTimer: ReturnType<typeof setTimeout> | null = null;
  let stopping: Promise<DaemonExitReason> | null = null;
  let resolveDone!: (reason: DaemonExitReason) => void;
  const done = new Promise<DaemonExitReason>((resolve) => (resolveDone = resolve));

  const checkIdle = () => {
    if (stopping || !Number.isFinite(idleExitMs)) return;
    if (!gw.isIdle()) {
      if (idleTimer) clearTimeout(idleTimer);
      idleTimer = null;
    } else if (!idleTimer) {
      idleTimer = setTimeout(
        () => {
          idleTimer = null;
          if (gw.isIdle()) void stop("idle");
        },
        Math.min(idleExitMs, 2 ** 31 - 1),
      );
    }
  };
  const unsubActivity = gw.onActivity(checkIdle);
  // Pairing windows expire without an event; re-check now and then.
  const idlePoll = setInterval(checkIdle, Math.min(5000, Math.max(50, idleExitMs / 4)));
  idlePoll.unref?.();

  const onSignal = () => void stop("signal");
  if (opts.handleSignals !== false) for (const s of SIGNALS) process.on(s, onSignal);

  const stop = (reason: DaemonExitReason = "requested"): Promise<DaemonExitReason> => {
    stopping ??= (async () => {
      log.info("gateway shutting down", { reason });
      unsubActivity();
      clearInterval(idlePoll);
      if (idleTimer) clearTimeout(idleTimer);
      if (opts.handleSignals !== false) for (const s of SIGNALS) process.off(s, onSignal);
      await ctl.stop().catch(() => undefined);
      await gw.stop().catch((err) => log.warn("gateway stop failed", { error: errorMessage(err) }));
      try {
        opts.sessions.close();
      } catch {
        // already closed
      }
      removeGatewayState(opts.stateDir, process.pid);
      releaseLock();
      resolveDone(reason);
      return reason;
    })();
    return stopping;
  };
  requestStop = (reason) => void stop(reason);
  checkIdle();

  return { gateway: gw, control: ctl, state, done, stop };
}

export interface RunningGateway {
  state: GatewayStateFile;
  control: GatewayControlClient;
}

/**
 * Whether a gateway is serving for `stateDir`: gateway.json is valid, its pid
 * is alive, and its control listener answers with that pid (so a reused pid
 * or a stale file is not mistaken for a gateway).
 */
export async function isGatewayRunning(
  stateDir: string,
  opts: { timeoutMs?: number; fetch?: typeof fetch } = {},
): Promise<RunningGateway | null> {
  const state = readGatewayState(stateDir);
  if (!state || !isPidAlive(state.pid)) return null;
  const control = new GatewayControlClient({
    port: state.controlPort,
    token: state.controlToken,
    timeoutMs: opts.timeoutMs ?? 1000,
    fetch: opts.fetch,
  });
  try {
    const status = await control.status();
    return status.pid === state.pid ? { state, control } : null;
  } catch {
    return null;
  }
}

export class GatewayStartError extends Error {
  override name = "GatewayStartError";
}

/**
 * Return the running gateway, starting one through `spawn` if needed. `spawn`
 * is injected because only the CLI knows how to launch itself detached
 * (`wrapper gateway run`); it should return once the process is launched.
 */
export async function ensureGatewayRunning(opts: {
  stateDir: string;
  spawn: () => void | Promise<void>;
  timeoutMs?: number;
  pollMs?: number;
}): Promise<RunningGateway> {
  const running = await isGatewayRunning(opts.stateDir);
  if (running) return running;
  await opts.spawn();
  const deadline = Date.now() + (opts.timeoutMs ?? 10_000);
  while (Date.now() < deadline) {
    await sleep(opts.pollMs ?? 100);
    const started = await isGatewayRunning(opts.stateDir);
    if (started) return started;
  }
  throw new GatewayStartError("the gateway did not start in time");
}
