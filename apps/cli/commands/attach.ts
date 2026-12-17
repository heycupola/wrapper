import * as p from "@clack/prompts";
import { createLogger } from "@repo/logger";
import pc from "picocolors";
import { startAttachClient, type AttachStatus } from "../client/attach-client";
import {
  findSession,
  findSessionByPort,
  latestSession,
  listSessions,
  type SessionRecord,
} from "../registry/sessions";
import { PrefixFilter, type PrefixCommand } from "../shell/prefix";
import { env } from "../util/env";
import {
  bell,
  clearTitle,
  formatControlsHint,
  formatSessionHud,
  inlineMessage,
  setTitle,
  type SessionHudStatus,
} from "../util/feedback";
import { resolvePrefix } from "../util/prefix-config";
import { installShutdownHandlers } from "../util/signals";
import { command, fail, tag, warn } from "../util/ui";

const log = createLogger("attach");

/**
 * `wrapper attach` — connect this terminal to a session running on this
 * machine.
 *
 * Resolution order for the target session:
 *   1. `--id <sessionId>` if provided.
 *   2. `--port <number>` if provided.
 *   3. Single live registry entry → use it.
 *   4. Multiple live entries → interactive picker.
 *   5. No live entries → fail with a hint.
 *
 * Every path ends at a registry record, because the loopback server requires
 * the record's `localToken`.
 */

export interface AttachOptions {
  id?: string;
  port?: number;
}

const SIGINT_EXIT = 130;

export async function runAttach(opts: AttachOptions): Promise<void> {
  const target = await resolveTarget(opts);
  if (!target) process.exit(2);
  if (!target.localToken) {
    process.stderr.write(
      `${fail(`session ${target.id} has no local token in the registry.`)} Restart that session.\n`,
    );
    process.exit(1);
  }

  const url = `ws://127.0.0.1:${target.port}?token=${target.localToken}`;
  // The loopback token is a credential; keep it out of logs and scrollback.
  const safeUrl = url.replace(/token=[^&]+/, "token=***");
  const prefix = resolvePrefix();
  log.info("attaching", { url: safeUrl, sessionId: target.id });
  const sessionTag = target.id.slice(0, 6);
  process.stderr.write(`${tag()} attaching to ${pc.cyan(sessionTag)} ${pc.dim(safeUrl)}\n`);
  process.stderr.write(
    `${tag()} ${pc.dim(`${formatControlsHint("viewer", prefix.label)} · session keeps running`)}\n`,
  );

  let userAborted = false;
  let attachStatus: AttachStatus = "connecting";

  const hudStatus = (): SessionHudStatus => {
    if (attachStatus === "closed") return "offline";
    return attachStatus === "connected" ? "local" : "connecting";
  };

  const paintViewerTitle = (armed = false): void => {
    if (!env.hudEnabled) return;
    setTitle(formatSessionHud({ role: "viewer", sessionTag, status: hudStatus(), armed }));
  };

  /*
   * Wrapper's keystroke prefix on the attach side. The host has its own
   * filter for share/unshare; here we expose only the actions that make
   * sense for a viewer:
   *
   *   Ctrl+\ d   — disconnect this viewer (session keeps running)
   *   Ctrl+\ ?   — quick status to stderr
   *
   * `share`, `unshare` and `typing` arrive too but are ignored: only the
   * host controls sharing.
   */
  const handlePrefixCommand = (cmd: PrefixCommand): void => {
    switch (cmd) {
      case "detach":
        userAborted = true;
        log.info("detach requested via prefix", { sessionId: target.id });
        // Title back to normal before we close the socket so the
        // "● wrapper armed" overlay doesn't outlive the viewer.
        clearTitle();
        void handle.detach();
        break;
      case "status":
        inlineMessage(`viewing ${sessionTag} status=${hudStatus()} port=${target.port}`);
        paintViewerTitle();
        break;
      case "share":
      case "unshare":
      case "typing":
        // Bell-only hint so the user knows the keystroke landed somewhere.
        inlineMessage("only the session host can share/unshare");
        bell();
        break;
    }
  };

  const prefixFilter = new PrefixFilter({
    prefix: prefix.byte,
    onCommand: handlePrefixCommand,
    onForward: (data) => handle.forwardInput(data),
    onArmedChange: (armed) => {
      paintViewerTitle(armed);
      if (armed) bell();
    },
  });

  const handle = startAttachClient({
    url,
    initialSize: {
      cols: process.stdout.columns ?? 80,
      rows: process.stdout.rows ?? 24,
    },
    connectRetries: 5,
    connectRetryDelayMs: 100,
    interceptStdin: (chunk) => prefixFilter.process(chunk),
    onStatusChange: (next) => {
      attachStatus = next;
      paintViewerTitle();
    },
    onTerminalTitle: () => paintViewerTitle(),
  });

  // Initial title so the user sees this is a viewer window.
  paintViewerTitle();

  const signals = installShutdownHandlers({
    onShutdown: async () => {
      userAborted = true;
      clearTitle();
      await handle.detach();
    },
  });

  const result = await handle.done;
  signals.dispose();
  // Always restore the title — every exit branch below ends the viewer.
  clearTitle();

  if (userAborted) {
    log.info("detached by user");
    process.exit(SIGINT_EXIT);
  }
  if (result.reason === "error" && result.error) {
    log.error("attach failed", { error: result.error.message });
    process.stderr.write(`${fail(`attach failed: ${result.error.message}`)}\n`);
    process.exit(1);
  }
  if (result.reason === "session_closed") {
    log.info("session closed by host", { exitCode: result.exitCode });
    process.exit(result.exitCode ?? 0);
  }
  log.info("disconnected", { reason: result.reason });
  process.exit(0);
}

async function resolveTarget(opts: AttachOptions): Promise<SessionRecord | null> {
  if (opts.id) {
    const found = findSession(opts.id);
    if (!found) {
      process.stderr.write(`${fail(`no live session with id ${opts.id} on this machine.`)}\n`);
    }
    return found;
  }

  if (opts.port) {
    const found = findSessionByPort(opts.port);
    if (!found) {
      process.stderr.write(
        `${fail(`no live session on port ${opts.port}.`)} Run ${command("wrapper status")}\n`,
      );
    }
    return found;
  }

  const sessions = listSessions();
  if (sessions.length === 0) {
    process.stderr.write(
      `${warn("no live sessions.")} Start one with ${command("wrapper share")} or ${command("wrapper run -- <cmd>")}\n`,
    );
    return null;
  }
  if (sessions.length === 1) return sessions[0]!;

  return await pickSession(sessions);
}

async function pickSession(sessions: SessionRecord[]): Promise<SessionRecord | null> {
  const sorted = sessions.toSorted((a, b) => b.createdAt.localeCompare(a.createdAt));
  const choice = await p.select({
    message: "Multiple sessions are live. Pick one:",
    options: sorted.map((s) => ({
      value: s.id,
      label: `${s.id}  port=${s.port}  pid=${s.pid}`,
      hint: `${shortShell(s.shell)}  ${shortenHome(s.cwd)}`,
    })),
    initialValue: latestSession()?.id,
  });
  if (p.isCancel(choice)) return null;
  return sorted.find((s) => s.id === choice) ?? null;
}

function shortShell(path: string): string {
  return path.split("/").pop() ?? path;
}

function shortenHome(path: string): string {
  const home = process.env.HOME;
  if (!home) return path;
  return path.startsWith(home) ? `~${path.slice(home.length)}` : path;
}
