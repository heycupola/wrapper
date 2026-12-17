#!/usr/bin/env bun
import { initLogger } from "@repo/logger";
import { Command } from "commander";
import pc from "picocolors";
import { runAttach } from "./commands/attach";
import { runInit } from "./commands/init";
import { runInstall } from "./commands/install";
import { runLogs } from "./commands/logs";
import { runNotify } from "./commands/notify";
import { runRun } from "./commands/run";
import { runShare } from "./commands/share";
import { runShellHost } from "./commands/shell-host";
import { runStatus } from "./commands/status";
import { runUninstall } from "./commands/uninstall";
import type { SupportedShell } from "./shell/detect";
import { configureBundledPtyHelper } from "./util/bundled-helper";
import { env } from "./util/env";
import { renderBanner } from "./util/ui";
import pkg from "./package.json";

configureBundledPtyHelper();

// Single source of truth: the published package version. Keeping this in sync
// with package.json ensures `wrapper --version` matches release/Homebrew.
const VERSION = pkg.version;
const SUPPORTED_SHELLS: SupportedShell[] = ["zsh", "bash", "fish"];

// `wrapper logs` reads the log file — calling `initLogger()` would truncate
// it in dev mode (debug-log behaviour, see @repo/logger). Skip the boot for
// that one command so users always see the live tail. Everything else boots
// the logger early so a dev run starts with a fresh log file.
if (process.argv[2] !== "logs") {
  await initLogger();
}

const program = new Command();
program
  .name("wrapper")
  .description("Wrapper — bring your terminal to your phone, on demand")
  .version(VERSION)
  .addHelpText("before", () => renderBanner({ version: VERSION, envLabel: env.label }))
  .configureHelp({
    styleTitle: (title) => pc.bold(title),
    styleSubcommandText: (text) => pc.cyan(text),
    styleOptionText: (text) => pc.green(text),
    styleArgumentText: (text) => pc.yellow(text),
    styleDescriptionText: (text) => pc.dim(text),
    styleCommandText: (text) => pc.cyan(text),
  });

program
  .command("install")
  .description("Optional: wrap every new terminal by patching your shell config")
  .option("-s, --shell <list>", "comma-separated list of shells (zsh,bash,fish)")
  .option("--all", "install for every detected shell")
  .option("-i, --interactive", "always show the picker, even with one shell")
  .option("-y, --yes", "skip the confirmation prompt")
  .option("--dry-run", "print the files and block that would be written")
  .action(async (raw) => {
    await runInstall({
      shellsCsv: raw.shell,
      all: Boolean(raw.all),
      interactive: Boolean(raw.interactive),
      yes: Boolean(raw.yes),
      dryRun: Boolean(raw.dryRun),
    });
  });

program
  .command("uninstall")
  .description("Remove Wrapper from your shell config")
  .option("-s, --shell <list>", "comma-separated list of shells (zsh,bash,fish)")
  .option("--all", "uninstall from every detected shell")
  .option("-y, --yes", "skip the confirmation prompt")
  .action(async (raw) => {
    await runUninstall({
      shellsCsv: raw.shell,
      all: Boolean(raw.all),
      yes: Boolean(raw.yes),
    });
  });

program
  .command("init")
  .description("Print the eval/source snippet for the given shell (used by wrapper install)")
  .argument("<shell>", `one of: ${SUPPORTED_SHELLS.join(", ")}`)
  .action(async (rawShell: string) => {
    const shell = rawShell.toLowerCase() as SupportedShell;
    if (!SUPPORTED_SHELLS.includes(shell)) {
      process.stderr.write(`wrapper: unsupported shell '${rawShell}'\n`);
      process.exit(2);
    }
    await runInit({ shell });
  });

program
  .command("share")
  .description(
    "Wrap a shell or command and share it with paired devices (does not patch your shell config)",
  )
  .argument("[command...]", "command to wrap (defaults to $SHELL)")
  .option("-p, --port <number>", "force a specific port (default: OS-assigned)")
  .option("--writable", "let view-only devices type (default: watch only)")
  .action(async (command: string[], raw) => {
    await runShare({
      command,
      port: raw.port ? Number(raw.port) : undefined,
      writable: Boolean(raw.writable),
    });
  });

program
  .command("run")
  .description("Wrap one command without sharing (does not patch your shell config)")
  .argument("<command...>", "command to wrap, e.g. claude")
  .option("-p, --port <number>", "force a specific port (default: OS-assigned)")
  .option("--share", "share immediately after the host starts")
  .option("--writable", "let view-only devices type when shared")
  .action(async (command: string[], raw) => {
    await runRun({
      command,
      port: raw.port ? Number(raw.port) : undefined,
      share: Boolean(raw.share),
      writable: Boolean(raw.writable),
    });
  });

program
  .command("shell-host")
  .description("Wrap the current shell (used internally by `wrapper init`)")
  .option("-s, --shell <path>", "shell binary to spawn (defaults to $SHELL)")
  .option("-p, --port <number>", "force a specific port (default: OS-assigned)")
  .option("--share", "share immediately after the host starts")
  .option("--writable", "let view-only devices type when shared")
  .action(async (raw) => {
    await runShellHost({
      shell: raw.shell,
      port: raw.port ? Number(raw.port) : undefined,
      shareOnStart: Boolean(raw.share),
      writableOnStart: Boolean(raw.writable),
    });
  });

program
  .command("attach")
  .description("Attach the current terminal to a Wrapper session on this machine")
  .option("-i, --id <sessionId>", "specific session id (skips picker)")
  .option("-p, --port <number>", "session by local port (skips picker)")
  .action(async (raw) => {
    await runAttach({
      id: raw.id,
      port: raw.port ? Number(raw.port) : undefined,
    });
  });

program
  .command("notify")
  .description(
    "Ring the session's doorbell: a desktop notification (run inside a wrapped terminal)",
  )
  .action(async () => {
    await runNotify();
  });

program
  .command("status")
  .description("List active Wrapper sessions on this machine")
  .action(async () => {
    await runStatus();
  });

program
  .command("logs")
  .description("Tail the Wrapper log file")
  .option("-f, --follow", "stream new lines as they arrive", false)
  .option("-n, --tail <number>", "number of lines to print first", "200")
  .action(async (raw) => {
    await runLogs({
      follow: Boolean(raw.follow),
      tail: Number(raw.tail),
    });
  });

await program.parseAsync(process.argv);
