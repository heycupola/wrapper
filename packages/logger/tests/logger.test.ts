import { describe, expect, test } from "bun:test";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import * as logger from "../index";

describe("@repo/logger", () => {
  test("exports only local logging and path helpers", () => {
    expect(Object.keys(logger).toSorted()).toEqual([
      "createLogger",
      "getConfigDir",
      "getLogsDir",
      "initLogger",
    ]);
  });

  test("writes tagged lines to the configured log file", () => {
    const logFile = join(mkdtempSync(join(tmpdir(), "wrapper-logger-")), "test.log");
    const previous = process.env.WRAPPER_LOG_FILE;
    process.env.WRAPPER_LOG_FILE = logFile;
    const previousLevel = process.env.WRAPPER_LOG;
    process.env.WRAPPER_LOG_FILE = logFile;
    process.env.WRAPPER_LOG = "warn";
    try {
      const log = logger.createLogger("unit");
      log.info("hidden below the warn threshold");
      log.warn("hello", { n: 1 });
      log.error("broken");
    } finally {
      if (previous === undefined) delete process.env.WRAPPER_LOG_FILE;
      else process.env.WRAPPER_LOG_FILE = previous;
      if (previousLevel === undefined) delete process.env.WRAPPER_LOG;
      else process.env.WRAPPER_LOG = previousLevel;
    }
    const text = readFileSync(logFile, "utf8");
    expect(text).toContain("[WARN] [unit] hello");
    expect(text).toContain('"n": 1');
    expect(text).toContain("[ERROR] [unit] broken");
    expect(text).not.toContain("hidden");
  });
});
