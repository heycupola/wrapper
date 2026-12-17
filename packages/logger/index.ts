import { createConsola } from "consola";
import { getConfig, getConfigDir, getLogsDir, type LoggerConfig, type LogLevel } from "./config";
import { clearLogFile, createFileReporter } from "./transports/file";

// Consola levels: fatal/error 0, warn 1, log 2, info 3, debug 4.
const LEVEL_MAP: Record<LogLevel, number> = {
  debug: 4,
  info: 3,
  warn: 1,
  error: 0,
  off: -1,
};

let config: LoggerConfig | null = null;
let initialized = false;

function getOrInitConfig(): LoggerConfig {
  if (!config) {
    config = getConfig();
  }
  return config;
}

/** Load config. In dev mode this also truncates the log file. */
export async function initLogger(): Promise<void> {
  if (initialized) return;
  config = getConfig();

  if (config.isDev) {
    clearLogFile(config.logFile);
  }

  initialized = true;
}

export function createLogger(tag: string): ReturnType<typeof createConsola> {
  const cfg = getOrInitConfig();
  const level = LEVEL_MAP[cfg.level] ?? 3;

  if (cfg.isDev && !cfg.isCI) {
    const logger = createConsola({ level, defaults: { tag } });
    logger.addReporter(createFileReporter(cfg.logFile));
    return logger;
  }

  return createConsola({
    level,
    reporters: [createFileReporter(cfg.logFile)],
    defaults: { tag },
  });
}

export { getConfigDir, getLogsDir };
export type { LogLevel, LoggerConfig };
